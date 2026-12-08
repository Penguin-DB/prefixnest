use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::error::Error;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const MAX_ARCHIVE_BYTES: u64 = 8 * 1024 * 1024 * 1024;
const MAX_UNPACKED_BYTES: u64 = 16 * 1024 * 1024 * 1024;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default = "default_initialization_timeout")]
    pub initialization_timeout_seconds: u64,
    pub sources: BTreeMap<String, Source>,
}

pub(crate) fn default_initialization_timeout() -> u64 {
    300
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub kind: SourceKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    #[serde(default)]
    pub subpath: PathBuf,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runner: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steam_path: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, clap::ValueEnum)]
#[serde(rename_all = "kebab-case")]
pub enum SourceKind {
    Wine,
    Proton,
    WineBase,
    ProtonBase,
}

pub fn validate_location(source: &Source) -> Result<()> {
    if source.path.is_some() == source.url.is_some() {
        return Err("a source must specify exactly one of path or url".into());
    }
    if source
        .subpath
        .components()
        .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
    {
        return Err("source subpath must stay inside the source".into());
    }
    if let Some(path) = &source.path {
        if !path.is_absolute() {
            return Err("source path must be absolute".into());
        }
        if source.sha256.is_some() {
            return Err("sha256 is only valid for a URL source".into());
        }
    }
    if let Some(url) = &source.url {
        let url = reqwest::Url::parse(url)?;
        if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
            return Err("source URL must be HTTPS without embedded credentials".into());
        }
        let digest = source
            .sha256
            .as_deref()
            .ok_or("URL source requires sha256")?;
        if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("sha256 must contain exactly 64 hexadecimal characters".into());
        }
    }
    Ok(())
}

pub fn resolve(source: &Source, cache: &Path) -> Result<PathBuf> {
    validate_location(source)?;
    let root = match (&source.path, &source.url) {
        (Some(path), None) => fs::canonicalize(path)?,
        (None, Some(url)) => download(
            url,
            source
                .sha256
                .as_deref()
                .ok_or("URL source requires sha256")?,
            cache,
        )?,
        _ => unreachable!(),
    };
    let result = if source.subpath.as_os_str().is_empty() {
        root.clone()
    } else {
        fs::canonicalize(root.join(&source.subpath))?
    };
    if !result.starts_with(&root) {
        return Err("source subpath resolves outside the source".into());
    }
    Ok(result)
}

fn download(url: &str, digest: &str, cache: &Path) -> Result<PathBuf> {
    if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("sha256 must contain exactly 64 hexadecimal characters".into());
    }
    let digest = digest.to_ascii_lowercase();
    let parsed = reqwest::Url::parse(url)?;
    if parsed.scheme() != "https" || parsed.username() != "" || parsed.password().is_some() {
        return Err("source URL must be HTTPS without embedded credentials".into());
    }
    fs::create_dir_all(cache)?;
    let destination = cache.join(&digest);
    if fs::symlink_metadata(&destination).is_ok_and(|m| m.file_type().is_dir()) {
        return Ok(fs::canonicalize(destination)?);
    }
    if fs::symlink_metadata(&destination).is_ok() {
        return Err(format!("cached source {} is not a directory", destination.display()).into());
    }
    let temp = tempfile::Builder::new()
        .prefix(".download-")
        .tempdir_in(cache)?;
    let archive_path = temp.path().join("archive");
    let client = reqwest::blocking::Client::builder()
        .user_agent(concat!("PrefixNest/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(30))
        .timeout(Duration::from_secs(3600))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 10 || attempt.url().scheme() != "https" {
                attempt.stop()
            } else {
                attempt.follow()
            }
        }))
        .build()?;
    let mut response = client
        .get(parsed)
        .send()
        .map_err(|error| error.without_url())?
        .error_for_status()
        .map_err(|error| error.without_url())?;
    if !response.status().is_success() {
        return Err(format!("download returned HTTP {}", response.status()).into());
    }
    if response
        .content_length()
        .is_some_and(|n| n > MAX_ARCHIVE_BYTES)
    {
        return Err("download exceeds the archive size limit".into());
    }
    let mut file = File::create(&archive_path)?;
    let mut hasher = Sha256::new();
    let mut total = 0u64;
    let mut buffer = [0; 65536];
    loop {
        let count = response.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        total += count as u64;
        if total > MAX_ARCHIVE_BYTES {
            return Err("download exceeds the archive size limit".into());
        }
        hasher.update(&buffer[..count]);
        file.write_all(&buffer[..count])?;
    }
    file.flush()?;
    if format!("{:x}", hasher.finalize()) != digest {
        return Err("downloaded archive SHA-256 does not match the configured value".into());
    }
    let extracted = temp.path().join("contents");
    fs::create_dir(&extracted)?;
    extract_archive(File::open(archive_path)?, &extracted)?;
    fs::rename(&extracted, &destination)?;
    Ok(destination)
}

pub(crate) fn extract_archive(input: impl Read, extracted: &Path) -> Result<()> {
    extract_archive_with_limit(input, extracted, MAX_UNPACKED_BYTES)
}

pub(crate) fn extract_archive_with_limit(
    input: impl Read,
    extracted: &Path,
    max_unpacked_bytes: u64,
) -> Result<()> {
    let mut input = BufReader::new(input);
    let magic = input.fill_buf()?;
    let decoded: Box<dyn Read> = if magic.starts_with(&[0x1f, 0x8b]) {
        Box::new(GzDecoder::new(input))
    } else if magic.starts_with(&[0xfd, 0x37, 0x7a, 0x58, 0x5a, 0x00]) {
        Box::new(xz2::read::XzDecoder::new(input))
    } else if magic.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
        Box::new(zstd::stream::read::Decoder::new(input)?)
    } else {
        return Err("unsupported archive compression (expected gzip, xz, or zstd)".into());
    };
    let mut archive = tar::Archive::new(decoded);
    let mut size = 0u64;
    let mut count = 0u64;
    for entry in archive.entries()? {
        let mut entry = entry?;
        count += 1;
        if count > 1_000_000 {
            return Err("archive contains too many entries".into());
        }
        let kind = entry.header().entry_type();
        size = size
            .checked_add(entry.size())
            .ok_or("archive size overflow")?;
        if size > max_unpacked_bytes {
            return Err("archive exceeds the extracted size limit".into());
        }
        if kind.is_pax_global_extensions() {
            if let Some(extensions) = entry.pax_extensions()? {
                for extension in extensions {
                    if extension?.key_bytes() != b"comment" {
                        return Err("archive has unsupported global PAX metadata".into());
                    }
                }
            }
            continue;
        }
        if !(kind.is_file() || kind.is_dir() || kind.is_symlink() || kind.is_hard_link()) {
            return Err(format!("archive contains unsupported entry type: {kind:?}").into());
        }
        if !entry.unpack_in(extracted)? {
            return Err("archive contains a path outside its destination".into());
        }
    }
    Ok(())
}

pub fn load(path: &Path) -> Result<Config> {
    let contents = fs::read(path)
        .map_err(|e| io::Error::new(e.kind(), format!("cannot read {}: {e}", path.display())))?;
    Ok(serde_json::from_slice(&contents)?)
}

#[cfg(test)]
#[path = "../tests/unit/source.rs"]
mod tests;
