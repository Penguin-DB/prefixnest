use crate::source::{self, Config, Source, SourceKind};
use crate::{name, Result};
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};

fn config_path(path: &Path) -> Result<PathBuf> {
    let file = path.file_name().ok_or("config must name a file")?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    Ok(fs::canonicalize(parent)?.join(file))
}

fn with_lock<T>(path: &Path, action: impl FnOnce(&Path) -> Result<T>) -> Result<T> {
    let path = config_path(path)?;
    let mut lock_name = path.as_os_str().to_os_string();
    lock_name.push(".lock");
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(PathBuf::from(lock_name))?;
    // Lock the canonical configuration path across different data directories.
    if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX) } != 0 {
        return Err(io::Error::last_os_error().into());
    }
    action(&path)
}

fn save(path: &Path, config: &Config) -> Result<()> {
    let permissions = match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_file() => Some(metadata.permissions()),
        Ok(_) => return Err("configuration must be a regular file, not a symlink".into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    let mut temp =
        tempfile::NamedTempFile::new_in(path.parent().ok_or("invalid configuration path")?)?;
    if let Some(permissions) = permissions {
        temp.as_file().set_permissions(permissions)?;
    }
    serde_json::to_writer_pretty(&mut temp, config)?;
    writeln!(temp)?;
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    Ok(())
}

pub fn add(path: &Path, key: &str, value: Source) -> Result<()> {
    name(key)?;
    source::validate_location(&value)?;
    if value.steam_path.as_ref().is_some_and(|p| !p.is_absolute()) {
        return Err("steam_path must be absolute".into());
    }
    match value.kind {
        SourceKind::Wine | SourceKind::Proton => {
            if value.runner.is_some() {
                return Err("runner is only valid for a base source".into());
            }
            if value.kind == SourceKind::Proton && value.steam_path.is_none() {
                return Err("Proton source requires steam_path".into());
            }
            if value.kind == SourceKind::Wine && value.steam_path.is_some() {
                return Err("steam_path is only valid for a Proton runner".into());
            }
        }
        SourceKind::WineBase | SourceKind::ProtonBase => {
            if value.runner.is_none() || value.steam_path.is_some() {
                return Err("base source requires runner and cannot specify steam_path".into());
            }
        }
    }
    with_lock(path, |path| {
        let mut config = match fs::symlink_metadata(path) {
            Ok(metadata) if metadata.file_type().is_file() => source::load(path)?,
            Ok(_) => return Err("configuration must be a regular file, not a symlink".into()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Config {
                initialization_timeout_seconds: source::default_initialization_timeout(),
                sources: BTreeMap::new(),
            },
            Err(e) => return Err(e.into()),
        };
        if config.sources.contains_key(key) {
            return Err(format!("source already exists: {key}").into());
        }
        if let Some(runner) = &value.runner {
            let actual = config
                .sources
                .get(runner)
                .ok_or("base runner source does not exist")?;
            if !matches!(
                (value.kind, actual.kind),
                (SourceKind::WineBase, SourceKind::Wine)
                    | (SourceKind::ProtonBase, SourceKind::Proton)
            ) {
                return Err("base and runner source kinds do not match".into());
            }
        }
        config.sources.insert(key.into(), value);
        save(path, &config)
    })
}

pub fn remove(path: &Path, key: &str) -> Result<()> {
    name(key)?;
    with_lock(path, |path| {
        if !fs::symlink_metadata(path)?.file_type().is_file() {
            return Err("configuration must be a regular file, not a symlink".into());
        }
        let mut config = source::load(path)?;
        if config
            .sources
            .values()
            .any(|source| source.runner.as_deref() == Some(key))
        {
            return Err("source is referenced by a configured base source".into());
        }
        if config.sources.remove(key).is_none() {
            return Err(format!("unknown source: {key}").into());
        }
        save(path, &config)
    })
}
