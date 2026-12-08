use crate::source::{Source, SourceKind};
use crate::Result;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::PathBuf;
use std::time::Duration;

const MAX_RESPONSE: u64 = 8 * 1024 * 1024;

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Family {
    GeProton,
    WineKron4ek,
}

impl Family {
    fn repository(self) -> (&'static str, &'static str) {
        match self {
            Self::GeProton => ("GloriousEggroll", "proton-ge-custom"),
            Self::WineKron4ek => ("Kron4ek", "Wine-Builds"),
        }
    }

    fn kind(self) -> SourceKind {
        match self {
            Self::GeProton => SourceKind::Proton,
            Self::WineKron4ek => SourceKind::Wine,
        }
    }
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    digest: Option<String>,
    size: u64,
}

#[derive(Serialize)]
pub struct CatalogRelease {
    tag: String,
    prerelease: bool,
    assets: Vec<CatalogAsset>,
}

#[derive(Serialize)]
struct CatalogAsset {
    name: String,
    url: String,
    sha256: Option<String>,
    size: u64,
}

fn supported(name: &str) -> bool {
    [".tar.gz", ".tar.xz", ".tar.zst"]
        .iter()
        .any(|suffix| name.ends_with(suffix))
}

fn digest(asset: &Asset) -> Option<String> {
    let value = asset.digest.as_deref()?.strip_prefix("sha256:")?;
    (value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| value.to_ascii_lowercase())
}

fn check_url(family: Family, url: &str) -> Result<()> {
    let url = reqwest::Url::parse(url)?;
    let (owner, repo) = family.repository();
    if url.scheme() != "https"
        || url.host_str() != Some("github.com")
        || url.port_or_known_default() != Some(443)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || !url
            .path()
            .starts_with(&format!("/{owner}/{repo}/releases/download/"))
    {
        return Err("catalog asset has an unexpected download URL".into());
    }
    Ok(())
}

pub(crate) fn request<T: for<'a> Deserialize<'a>>(url: reqwest::Url) -> Result<T> {
    let client = reqwest::blocking::Client::builder()
        .user_agent(concat!("PrefixNest/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(30))
        .timeout(Duration::from_secs(60))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 10 || attempt.url().scheme() != "https" {
                attempt.stop()
            } else {
                attempt.follow()
            }
        }))
        .build()?;
    let token = std::env::var("GH_TOKEN")
        .ok()
        .filter(|token| !token.is_empty())
        .or_else(|| {
            std::env::var("GITHUB_TOKEN")
                .ok()
                .filter(|token| !token.is_empty())
        });
    let response = api_request(&client, url, token.as_deref())
        .send()
        .map_err(|e| e.without_url())?
        .error_for_status()
        .map_err(|e| e.without_url())?;
    if !response.status().is_success() {
        return Err(format!("catalog returned HTTP {}", response.status()).into());
    }
    let mut bytes = Vec::new();
    response.take(MAX_RESPONSE + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_RESPONSE {
        return Err("catalog response is too large".into());
    }
    Ok(serde_json::from_slice(&bytes)?)
}

fn api_request(
    client: &reqwest::blocking::Client,
    url: reqwest::Url,
    token: Option<&str>,
) -> reqwest::blocking::RequestBuilder {
    let github_api = url.scheme() == "https"
        && url.host_str() == Some("api.github.com")
        && url.port_or_known_default() == Some(443);
    let request = client
        .get(url)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json");
    match (github_api, token.filter(|token| !token.is_empty())) {
        (true, Some(token)) => request.bearer_auth(token),
        _ => request,
    }
}

fn url(family: Family, tag: Option<&str>, page: u32) -> Result<reqwest::Url> {
    let (owner, repo) = family.repository();
    let mut url = reqwest::Url::parse("https://api.github.com/")?;
    {
        let mut segments = url.path_segments_mut().map_err(|_| "invalid catalog URL")?;
        segments.clear().extend(["repos", owner, repo, "releases"]);
        if let Some(tag) = tag {
            if tag.is_empty() {
                return Err("release tag must not be empty".into());
            }
            segments.push("tags").push(tag);
        }
    }
    if tag.is_none() {
        if page == 0 {
            return Err("catalog page must be at least 1".into());
        }
        url.query_pairs_mut()
            .append_pair("per_page", "30")
            .append_pair("page", &page.to_string());
    }
    Ok(url)
}

pub fn list(family: Family, page: u32) -> Result<Vec<CatalogRelease>> {
    let releases: Vec<Release> = request(url(family, None, page)?)?;
    let mut result = Vec::new();
    for release in releases {
        if release.draft {
            continue;
        }
        let mut assets = Vec::new();
        for asset in release.assets.into_iter().filter(|a| supported(&a.name)) {
            check_url(family, &asset.browser_download_url)?;
            let sha256 = digest(&asset);
            assets.push(CatalogAsset {
                name: asset.name,
                url: asset.browser_download_url,
                sha256,
                size: asset.size,
            });
        }
        result.push(CatalogRelease {
            tag: release.tag_name,
            prerelease: release.prerelease,
            assets,
        });
    }
    Ok(result)
}

fn select(
    family: Family,
    release: Release,
    tag: &str,
    name: &str,
    subpath: PathBuf,
    steam: Option<PathBuf>,
) -> Result<Source> {
    if release.draft || release.tag_name != tag {
        return Err("catalog release does not match the requested tag".into());
    }
    let asset = release
        .assets
        .into_iter()
        .find(|asset| asset.name == name)
        .ok_or("asset not found in the selected release")?;
    if !supported(&asset.name) {
        return Err("catalog asset is not a supported tar archive".into());
    }
    check_url(family, &asset.browser_download_url)?;
    let sha256 = digest(&asset)
        .ok_or("asset has no GitHub SHA-256 digest; register it manually with a trusted digest")?;
    Ok(Source {
        kind: family.kind(),
        path: None,
        url: Some(asset.browser_download_url),
        sha256: Some(sha256),
        subpath,
        runner: None,
        steam_path: steam,
    })
}

pub fn source(
    family: Family,
    tag: &str,
    asset: &str,
    subpath: PathBuf,
    steam: Option<PathBuf>,
) -> Result<Source> {
    let release = request(url(family, Some(tag), 1)?)?;
    select(family, release, tag, asset, subpath, steam)
}

#[cfg(test)]
#[path = "../tests/unit/catalog.rs"]
mod tests;
