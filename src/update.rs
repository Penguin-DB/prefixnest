use crate::{catalog, Result};
use semver::Version;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::fd::AsFd;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

const REPO: &str = "Penguin-DB/prefixnest";
const GIT_URL: &str = "https://github.com/Penguin-DB/prefixnest.git";
const MAX_ARCHIVE: u64 = 128 * 1024 * 1024;
const MAX_BINARY: u64 = 128 * 1024 * 1024;

#[derive(Clone, Copy, clap::ValueEnum)]
pub(crate) enum Method {
    Binary,
    Cargo,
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
    size: u64,
    digest: Option<String>,
}

fn release_version(release: &Release) -> Result<Version> {
    let tag = release
        .tag_name
        .strip_prefix('v')
        .ok_or("release tag must start with v")?;
    let version = Version::parse(tag)?;
    if release.draft || !version.build.is_empty() || release.prerelease != !version.pre.is_empty() {
        return Err("release is a draft or has inconsistent prerelease metadata".into());
    }
    if release.tag_name != format!("v{version}") {
        return Err("release tag is not a canonical version".into());
    }
    Ok(version)
}

fn latest(prerelease: bool) -> Result<(Release, Version)> {
    if prerelease {
        let mut best: Option<(Release, Version)> = None;
        for page in 1..=100 {
            let mut url =
                reqwest::Url::parse("https://api.github.com/repos/Penguin-DB/prefixnest/releases")?;
            url.query_pairs_mut()
                .append_pair("per_page", "100")
                .append_pair("page", &page.to_string());
            let releases: Vec<Release> = catalog::request(url)?;
            let last = releases.len() < 100;
            for release in releases {
                if release.draft {
                    continue;
                }
                let version = release_version(&release)?;
                if best.as_ref().is_none_or(|(_, current)| version > *current) {
                    best = Some((release, version));
                }
            }
            if last {
                return best.ok_or_else(|| "no stable or prerelease version found".into());
            }
        }
        return Err("release listing exceeded 100 pages".into());
    }
    let url =
        reqwest::Url::parse("https://api.github.com/repos/Penguin-DB/prefixnest/releases/latest")?;
    let release: Release = catalog::request(url)?;
    let version = release_version(&release)?;
    if release.prerelease {
        return Err("GitHub latest release is a prerelease".into());
    }
    Ok((release, version))
}

pub(crate) fn version(check: bool, prerelease: bool) -> Result<Value> {
    let current = Version::parse(env!("CARGO_PKG_VERSION"))?;
    if !check {
        return Ok(json!({ "version": current.to_string() }));
    }
    let (release, latest) = latest(prerelease)?;
    Ok(json!({
        "version": current.to_string(),
        "latest": latest.to_string(),
        "tag": release.tag_name,
        "update_available": latest > current,
    }))
}

pub(crate) fn upgrade(method: Method, yes: bool, prerelease: bool) -> Result<Value> {
    if !yes {
        return Err("upgrade replaces the installed executable; pass --yes to confirm".into());
    }
    let current = Version::parse(env!("CARGO_PKG_VERSION"))?;
    let (release, latest) = latest(prerelease)?;
    if latest <= current {
        return Ok(
            json!({ "version": current.to_string(), "latest": latest.to_string(), "upgraded": false }),
        );
    }
    match method {
        Method::Binary => upgrade_binary(&release, &latest)?,
        Method::Cargo => upgrade_cargo(&release.tag_name)?,
    }
    Ok(json!({ "previous": current.to_string(), "version": latest.to_string(), "upgraded": true }))
}

pub(crate) fn rollback(method: Method, yes: bool, requested: &str) -> Result<Value> {
    if !yes {
        return Err("rollback replaces the installed executable; pass --yes to confirm".into());
    }
    let version = Version::parse(requested)?;
    if !version.build.is_empty() || version.to_string() != requested {
        return Err("rollback requires a canonical version without build metadata".into());
    }
    let current = Version::parse(env!("CARGO_PKG_VERSION"))?;
    if version >= current {
        return Err("rollback version must be older than the installed version".into());
    }
    let mut url =
        reqwest::Url::parse("https://api.github.com/repos/Penguin-DB/prefixnest/releases/tags/")?;
    url.path_segments_mut()
        .map_err(|_| "invalid releases URL")?
        .pop_if_empty()
        .push(&format!("v{version}"));
    let release: Release = catalog::request(url)?;
    if release_version(&release)? != version {
        return Err("release does not match the requested version".into());
    }
    match method {
        Method::Binary => upgrade_binary(&release, &version)?,
        Method::Cargo => upgrade_cargo(&release.tag_name)?,
    }
    Ok(
        json!({ "previous": current.to_string(), "version": version.to_string(), "rolled_back": true }),
    )
}

fn executable_in(directory: &Path) -> Result<PathBuf> {
    let directory = fs::canonicalize(directory)?;
    let target = directory.join("prefixnest");
    let metadata = fs::symlink_metadata(&target)?;
    if !metadata.file_type().is_file() {
        return Err(format!("{} must be a regular file, not a symlink", target.display()).into());
    }
    if std::env::current_exe()? != target {
        return Err(format!(
            "running executable is not {}; refusing to replace a different installation",
            target.display()
        )
        .into());
    }
    Ok(target)
}

fn home() -> Result<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME").ok_or("HOME is not set")?);
    if !home.is_absolute() {
        return Err("HOME must be absolute".into());
    }
    Ok(home)
}

fn upgrade_cargo(tag: &str) -> Result<()> {
    let root = match std::env::var_os("CARGO_HOME") {
        Some(path) if !path.is_empty() => PathBuf::from(path),
        _ => home()?.join(".cargo"),
    };
    if !root.is_absolute() {
        return Err("CARGO_HOME must be absolute for upgrade".into());
    }
    executable_in(&root.join("bin"))?;
    let status = Command::new("cargo")
        .args([
            "install", "--git", GIT_URL, "--tag", tag, "--locked", "--force", "--root",
        ])
        .arg(&root)
        .stdin(Stdio::null())
        .stdout(Stdio::from(io::stderr().as_fd().try_clone_to_owned()?))
        .status()?;
    if !status.success() {
        return Err(format!("Cargo upgrade failed: {status}").into());
    }
    Ok(())
}

fn target() -> Result<&'static str> {
    match std::env::consts::ARCH {
        "x86_64" => Ok("x86_64-unknown-linux-gnu"),
        "aarch64" => Ok("aarch64-unknown-linux-gnu"),
        _ => Err("no binary release is available for this architecture".into()),
    }
}

fn select_asset<'a>(release: &'a Release, target: &str) -> Result<&'a Asset> {
    let name = format!("prefixnest-{}-{target}.tar.gz", release.tag_name);
    let mut matching = release.assets.iter().filter(|asset| asset.name == name);
    let asset = matching
        .next()
        .ok_or("release has no archive for this architecture")?;
    if matching.next().is_some() {
        return Err("release has duplicate archive assets".into());
    }
    let expected = format!(
        "https://github.com/{REPO}/releases/download/{}/{name}",
        release.tag_name
    );
    if asset.browser_download_url != expected {
        return Err("release archive has an unexpected URL".into());
    }
    if asset.size == 0 || asset.size > MAX_ARCHIVE {
        return Err("release archive size is invalid or too large".into());
    }
    let digest = asset
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
        .ok_or("release archive has no SHA-256 digest")?;
    if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("release archive has an invalid SHA-256 digest".into());
    }
    Ok(asset)
}

fn download(asset: &Asset, destination: &mut File) -> Result<()> {
    let client = reqwest::blocking::Client::builder()
        .user_agent(concat!("PrefixNest/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(30))
        .timeout(Duration::from_secs(300))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 10 || attempt.url().scheme() != "https" {
                attempt.stop()
            } else {
                attempt.follow()
            }
        }))
        .build()?;
    let response = client
        .get(&asset.browser_download_url)
        .send()
        .map_err(|e| e.without_url())?
        .error_for_status()
        .map_err(|e| e.without_url())?;
    if !response.status().is_success() {
        return Err(format!("release download returned HTTP {}", response.status()).into());
    }
    let mut bytes = Vec::new();
    response.take(MAX_ARCHIVE + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 != asset.size {
        return Err("release archive size does not match GitHub metadata".into());
    }
    let digest = format!("{:x}", Sha256::digest(&bytes));
    if !asset
        .digest
        .as_deref()
        .is_some_and(|expected| expected.eq_ignore_ascii_case(&format!("sha256:{digest}")))
    {
        return Err("release archive SHA-256 does not match GitHub metadata".into());
    }
    destination.write_all(&bytes)?;
    destination.flush()?;
    Ok(())
}

fn extract_binary(archive: &Path, expected_path: &str, output: &mut File) -> Result<()> {
    let decoder = flate2::read::GzDecoder::new(File::open(archive)?);
    let mut archive = tar::Archive::new(decoder);
    let mut found = false;
    let mut total_size = 0u64;
    let mut count = 0u64;
    for entry in archive.entries()? {
        let mut entry = entry?;
        count += 1;
        total_size = total_size
            .checked_add(entry.size())
            .ok_or("release archive size overflow")?;
        if count > 10_000 || total_size > 256 * 1024 * 1024 {
            return Err("release archive exceeds extraction limits".into());
        }
        if entry.path()?.as_ref() != Path::new(expected_path) {
            continue;
        }
        if found
            || !entry.header().entry_type().is_file()
            || entry.size() == 0
            || entry.size() > MAX_BINARY
        {
            return Err("invalid or duplicate executable in release archive".into());
        }
        io::copy(&mut entry, output)?;
        found = true;
    }
    if !found {
        return Err("release archive does not contain the expected executable".into());
    }
    Ok(())
}

fn prepare_replacement(
    archive_path: &Path,
    archive_binary: &str,
    parent: &Path,
    version: &Version,
) -> Result<tempfile::TempPath> {
    let mut replacement = tempfile::NamedTempFile::new_in(parent)?;
    extract_binary(archive_path, archive_binary, replacement.as_file_mut())?;
    replacement
        .as_file()
        .set_permissions(fs::Permissions::from_mode(0o755))?;
    replacement.as_file().sync_all()?;
    let replacement = replacement.into_temp_path();
    let output = Command::new(&replacement)
        .arg("--version")
        .stdin(Stdio::null())
        .output()?;
    if !output.status.success()
        || String::from_utf8_lossy(&output.stdout).trim() != format!("prefixnest {version}")
    {
        return Err("release executable reported an unexpected version".into());
    }
    Ok(replacement)
}

fn upgrade_binary(release: &Release, version: &Version) -> Result<()> {
    if !cfg!(target_env = "gnu") {
        return Err("binary upgrades require a glibc build".into());
    }
    let executable = executable_in(&home()?.join(".local/bin"))?;
    let target = target()?;
    let asset = select_asset(release, target)?;
    let temp = tempfile::tempdir()?;
    let archive_path = temp.path().join(&asset.name);
    download(asset, &mut File::create(&archive_path)?)?;
    let source_ref = format!("refs/tags/{}", release.tag_name);
    let status = Command::new("gh")
        .args(["attestation", "verify"])
        .arg(&archive_path)
        .args([
            "--repo",
            REPO,
            "--signer-workflow",
            "Penguin-DB/prefixnest/.github/workflows/release.yml",
            "--source-ref",
            &source_ref,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::from(io::stderr().as_fd().try_clone_to_owned()?))
        .status()?;
    if !status.success() {
        return Err(format!("release attestation verification failed: {status}").into());
    }
    let parent = executable.parent().ok_or("executable has no parent")?;
    let archive_binary = format!("prefixnest-{}-{target}/bin/prefixnest", release.tag_name);
    let replacement = prepare_replacement(&archive_path, &archive_binary, parent, version)?;
    executable_in(parent)?;
    replacement.persist(&executable)?;
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/update.rs"]
mod tests;
