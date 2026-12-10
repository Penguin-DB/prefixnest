use crate::cli::{Cli, Commands, GenerateCommand};
use crate::{paths, source};
use clap::{CommandFactory, Parser};
use serde::{Deserialize, Serialize};
use source::{Source, SourceKind};
use std::error::Error;
use std::fs;
use std::io;
use std::os::fd::{AsFd, AsRawFd};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub(crate) type Result<T> = std::result::Result<T, Box<dyn Error>>;

struct AppContext {
    root: PathBuf,
    config_path: Option<PathBuf>,
    lock: Option<fs::File>,
}

mod commands;

#[derive(Serialize, Deserialize)]
pub(crate) struct Base {
    pub(crate) name: String,
    pub(crate) kind: String,
    pub(crate) source: String,
    pub(crate) source_sha256: Option<String>,
    pub(crate) runner_source: String,
    pub(crate) runner_sha256: Option<String>,
    pub(crate) runner: PathBuf,
    pub(crate) steam_path: Option<PathBuf>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Prefix {
    pub(crate) name: String,
    pub(crate) base: String,
    pub(crate) kind: String,
    pub(crate) path: PathBuf,
    pub(crate) runner: PathBuf,
    pub(crate) steam_path: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) external: Option<External>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct External {
    pub(crate) data: PathBuf,
    pub(crate) device: u64,
    pub(crate) inode: u64,
}

pub(crate) fn name(value: &str) -> Result<()> {
    if value.is_empty()
        || value == "."
        || value == ".."
        || !value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    {
        return Err("names must contain only ASCII letters, digits, '.', '_' or '-'".into());
    }
    Ok(())
}

fn default_dir(variable: &str, fallback: &str) -> Result<PathBuf> {
    if let Some(value) = std::env::var_os(variable).filter(|v| !v.is_empty()) {
        let path = PathBuf::from(value);
        if !path.is_absolute() {
            return Err(format!("{variable} must be absolute").into());
        }
        return Ok(path.join("prefixnest"));
    }
    let home = std::env::var_os("HOME").ok_or("HOME is not set")?;
    let home = PathBuf::from(home);
    if !home.is_absolute() {
        return Err("HOME must be absolute".into());
    }
    Ok(home.join(fallback).join("prefixnest"))
}

fn config_file(path: Option<PathBuf>) -> Result<PathBuf> {
    match path {
        Some(path) => Ok(path),
        None => Ok(default_dir("XDG_CONFIG_HOME", ".config")?.join("config.json")),
    }
}

pub(crate) fn read_json<T: for<'a> Deserialize<'a>>(path: &Path) -> Result<T> {
    if !fs::symlink_metadata(path)?.file_type().is_file() {
        return Err(format!("metadata is not a regular file: {}", path.display()).into());
    }
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

pub(crate) fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    serde_json::to_writer_pretty(file, value)?;
    Ok(())
}

fn command_ok(command: &mut Command, what: &str) -> Result<()> {
    command.stdout(Stdio::from(io::stderr().as_fd().try_clone_to_owned()?));
    let status = command.status()?;
    if !status.success() {
        return Err(format!("{what} failed: {status}").into());
    }
    Ok(())
}

fn runner_ok(command: &mut Command, what: &str, seconds: u64, log: &Path) -> Result<()> {
    let deadline = Instant::now()
        .checked_add(Duration::from_secs(seconds))
        .ok_or("initialization timeout is too large")?;
    let file = fs::OpenOptions::new().create(true).append(true).open(log)?;
    eprintln!("{what}; runner output: {}", log.display());
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::from(file.try_clone()?))
        .stderr(Stdio::from(file))
        .spawn()?;
    loop {
        if let Some(status) = child.try_wait()? {
            if status.success() {
                return Ok(());
            }
            return Err(format!("{what} failed: {status}; see {}", log.display()).into());
        }
        if Instant::now() >= deadline {
            child.kill()?;
            child.wait()?;
            return Err(format!("{what} timed out after {seconds}s; see {}", log.display()).into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub(crate) fn cleanup_on_error<T>(result: Result<T>, path: &Path) -> Result<T> {
    match result {
        Ok(value) => Ok(value),
        Err(error) => {
            if let Err(cleanup) = fs::remove_dir_all(path) {
                return Err(format!(
                    "{error}; additionally failed to clean up {}: {cleanup}",
                    path.display()
                )
                .into());
            }
            Err(error)
        }
    }
}

fn base_source<'a>(config: &'a source::Config, key: &str) -> Result<&'a Source> {
    config
        .sources
        .get(key)
        .ok_or_else(|| format!("unknown source: {key}").into())
}

pub(crate) fn validate_prefix(data: &Path, kind: &str) -> Result<PathBuf> {
    if !fs::symlink_metadata(data)?.file_type().is_dir() {
        return Err("base data is not a directory".into());
    }
    let prefix = match kind {
        "wine" => data.to_path_buf(),
        "proton" => data.join("pfx"),
        _ => return Err("invalid runner kind".into()),
    };
    if !fs::symlink_metadata(&prefix)?.file_type().is_dir()
        || !fs::symlink_metadata(prefix.join("drive_c"))?
            .file_type()
            .is_dir()
        || !fs::symlink_metadata(prefix.join("system.reg"))?
            .file_type()
            .is_file()
    {
        return Err("invalid prefix: drive_c and system.reg must not be symlinks".into());
    }
    for registry in ["user.reg", "userdef.reg"] {
        match fs::symlink_metadata(prefix.join(registry)) {
            Ok(metadata) if !metadata.file_type().is_file() => {
                return Err(format!("{registry} must be a regular file").into());
            }
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error.into()),
            _ => {}
        }
    }
    Ok(prefix)
}

pub(crate) fn create_base(
    root: &Path,
    config: &source::Config,
    base_name: &str,
    source_name: &str,
) -> Result<Base> {
    name(base_name)?;
    if config.initialization_timeout_seconds == 0 {
        return Err("initialization_timeout_seconds must be greater than zero".into());
    }
    let selected = base_source(config, source_name)?;
    let (runner_source, imported, kind) = match selected.kind {
        SourceKind::Wine => (selected, false, "wine"),
        SourceKind::Proton => (selected, false, "proton"),
        SourceKind::WineBase | SourceKind::ProtonBase => {
            let runner = base_source(
                config,
                selected
                    .runner
                    .as_deref()
                    .ok_or("base source requires a runner source")?,
            )?;
            let compatible = matches!(
                (selected.kind, runner.kind),
                (SourceKind::WineBase, SourceKind::Wine)
                    | (SourceKind::ProtonBase, SourceKind::Proton)
            );
            if !compatible {
                return Err("base and runner source kinds do not match".into());
            }
            (
                runner,
                true,
                if selected.kind == SourceKind::WineBase {
                    "wine"
                } else {
                    "proton"
                },
            )
        }
    };
    let bases = root.join("bases");
    fs::create_dir_all(&bases)?;
    let final_dir = bases.join(base_name);
    fs::create_dir(&final_dir).map_err(|e| {
        io::Error::new(
            e.kind(),
            format!("cannot create base {}: {e}", final_dir.display()),
        )
    })?;
    let mut runner_started = false;
    let result = (|| {
        let cache = root.join("sources");
        let runner = source::resolve(runner_source, &cache)?;
        if !runner.is_file() || fs::metadata(&runner)?.permissions().mode() & 0o111 == 0 {
            return Err("runner source must resolve to an executable file".into());
        }
        if runner_source
            .steam_path
            .as_ref()
            .is_some_and(|path| !path.is_absolute())
        {
            return Err("steam_path must be absolute".into());
        }
        let steam_path = runner_source
            .steam_path
            .as_ref()
            .map(fs::canonicalize)
            .transpose()?;
        if kind == "proton" && !steam_path.as_ref().is_some_and(|path| path.is_dir()) {
            return Err("Proton runner source requires a Steam directory as steam_path".into());
        }
        let data = final_dir.join("data");
        fs::create_dir(&data)?;
        if imported {
            let source = source::resolve(selected, &cache)?;
            if !source.is_dir() {
                return Err("base source must resolve to a directory".into());
            }
            let source_prefix = validate_prefix(&source, kind)?;
            check_prefix_stopped(&Prefix {
                name: base_name.into(),
                base: base_name.into(),
                kind: kind.into(),
                path: source_prefix,
                runner: runner.clone(),
                steam_path: steam_path.clone(),
                external: None,
            })?;
            command_ok(
                Command::new("cp")
                    .args(["-a", "--"])
                    .arg(source.join("."))
                    .arg(&data),
                "base import",
            )?;
        } else if kind == "wine" {
            runner_started = true;
            runner_ok(
                Command::new(&runner)
                    .arg("wineboot")
                    .arg("-u")
                    .env_remove("STEAM_COMPAT_DATA_PATH")
                    .env_remove("STEAM_COMPAT_CLIENT_INSTALL_PATH")
                    .env("WINEPREFIX", &data),
                "Wine initialization",
                config.initialization_timeout_seconds,
                &final_dir.join("runner.log"),
            )?;
            wait_for_wine(
                &runner,
                &data,
                false,
                config.initialization_timeout_seconds,
                &final_dir.join("runner.log"),
            )?;
        } else {
            runner_started = true;
            runner_ok(
                Command::new(&runner)
                    .args(["run", "wineboot.exe", "-u"])
                    .env_remove("WINEPREFIX")
                    .env("STEAM_COMPAT_DATA_PATH", &data)
                    .env(
                        "STEAM_COMPAT_CLIENT_INSTALL_PATH",
                        steam_path.as_ref().ok_or("missing Steam path")?,
                    ),
                "Proton initialization",
                config.initialization_timeout_seconds,
                &final_dir.join("runner.log"),
            )?;
            wait_for_wine(
                &runner,
                &data.join("pfx"),
                true,
                config.initialization_timeout_seconds,
                &final_dir.join("runner.log"),
            )?;
        }
        validate_prefix(&data, kind)?;
        let base = Base {
            name: base_name.into(),
            kind: kind.into(),
            source: source_name.into(),
            source_sha256: selected.sha256.clone(),
            runner_source: if imported {
                selected
                    .runner
                    .as_ref()
                    .ok_or("missing runner source")?
                    .clone()
            } else {
                source_name.into()
            },
            runner_sha256: runner_source.sha256.clone(),
            runner,
            steam_path,
        };
        write_json(&final_dir.join("base.json"), &base)?;
        Ok(base)
    })();
    if runner_started {
        match result {
            Ok(base) => Ok(base),
            Err(error) => Err(format!("{error}; incomplete base retained at {} because runner processes may still be active", final_dir.display()).into()),
        }
    } else {
        cleanup_on_error(result, &final_dir)
    }
}

pub(crate) fn wineserver_path(runner: &Path, proton: bool) -> Result<PathBuf> {
    let parent = runner.parent().ok_or("runner has no parent directory")?;
    Ok(if proton {
        [
            parent.join("files/bin/wineserver"),
            parent.join("dist/bin/wineserver"),
        ]
        .into_iter()
        .find(|p| p.is_file())
        .ok_or("Proton wineserver not found")?
    } else {
        parent.join("wineserver")
    })
}

fn wait_for_wine(
    runner: &Path,
    prefix: &Path,
    proton: bool,
    timeout: u64,
    log: &Path,
) -> Result<()> {
    let server = wineserver_path(runner, proton)?;
    runner_ok(
        Command::new(server).arg("-w").env("WINEPREFIX", prefix),
        "waiting for wineserver",
        timeout,
        log,
    )
}

pub(crate) fn check_prefix_stopped(prefix: &Prefix) -> Result<()> {
    let server = wineserver_path(&prefix.runner, prefix.kind == "proton")?;
    let mut child = Command::new(server)
        .arg("-w")
        .env("WINEPREFIX", &prefix.path)
        .stdout(Stdio::from(io::stderr().as_fd().try_clone_to_owned()?))
        .spawn()?;
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if let Some(status) = child.try_wait()? {
            if status.success() {
                return Ok(());
            }
            return Err(format!("could not check wineserver: {status}").into());
        }
        if Instant::now() >= deadline {
            child.kill()?;
            child.wait()?;
            return Err("prefix is still in use; close its programs and try again".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

pub(crate) fn create_prefix(
    root: &Path,
    prefix_name: &str,
    base_name: &str,
    requested_path: Option<&Path>,
) -> Result<Prefix> {
    name(prefix_name)?;
    name(base_name)?;
    let base_dir = root.join("bases").join(base_name);
    if !fs::symlink_metadata(&base_dir)?.file_type().is_dir() {
        return Err("base is not a directory".into());
    }
    let base: Base = read_json(&base_dir.join("base.json"))?;
    if base.name != base_name {
        return Err("base metadata does not match its name".into());
    }
    let base_prefix = validate_prefix(&base_dir.join("data"), &base.kind)?;
    check_prefix_stopped(&Prefix {
        name: base_name.into(),
        base: base_name.into(),
        kind: base.kind.clone(),
        path: base_prefix,
        runner: base.runner.clone(),
        steam_path: base.steam_path.clone(),
        external: None,
    })?;
    let external_target = requested_path
        .map(|path| paths::new_external_path(path, root))
        .transpose()?;
    let prefixes = root.join("prefixes");
    fs::create_dir_all(&prefixes)?;
    let dest = prefixes.join(prefix_name);
    fs::create_dir(&dest).map_err(|e| {
        io::Error::new(
            e.kind(),
            format!("cannot create prefix {}: {e}", dest.display()),
        )
    })?;
    let mut created_external = false;
    let result = (|| {
        let (data, external) = if let Some(target) = &external_target {
            let external = create_external(&base_dir.join("data"), target, &base.kind)?;
            created_external = true;
            (target.clone(), Some(external))
        } else {
            let data = dest.join("data");
            fs::create_dir(&data)?;
            prefixnest::reflink_directory(&base_dir.join("data"), &data)?;
            (data, None)
        };
        if let Some(external) = &external {
            verify_external(external)?;
        }
        let path = validate_prefix(&data, &base.kind)?;
        let prefix = Prefix {
            name: prefix_name.into(),
            base: base_name.into(),
            kind: base.kind,
            path,
            runner: base.runner,
            steam_path: base.steam_path,
            external,
        };
        write_json(&dest.join("prefix.json"), &prefix)?;
        Ok(prefix)
    })();
    match (result, created_external, external_target) {
        (Err(error), true, Some(target)) => cleanup_on_error(
            Err(format!(
                "{error}; incomplete external directory retained at {}",
                target.display()
            )
            .into()),
            &dest,
        ),
        (result, _, _) => cleanup_on_error(result, &dest),
    }
}

fn create_external(base: &Path, target: &Path, kind: &str) -> Result<External> {
    match fs::symlink_metadata(target) {
        Ok(_) => {
            return Err(format!("external destination already exists: {}", target.display()).into())
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    let stage = tempfile::Builder::new()
        .prefix(".prefixnest-")
        .tempdir_in(target.parent().ok_or("external path has no parent")?)?;
    let result = (|| {
        prefixnest::reflink_directory(base, stage.path())?;
        validate_prefix(stage.path(), kind)?;
        let metadata = fs::symlink_metadata(stage.path())?;
        paths::publish_new(stage.path(), target)?;
        Ok(External {
            data: target.to_path_buf(),
            device: metadata.dev(),
            inode: metadata.ino(),
        })
    })();
    match result {
        Ok(external) => {
            // The staging path was renamed; do not clean up a new entry at that path.
            let _ = stage.keep();
            Ok(external)
        }
        Err(error) => {
            if let Err(cleanup) = stage.close() {
                return Err(format!(
                    "{error}; additionally failed to clean temporary directory: {cleanup}"
                )
                .into());
            }
            Err(error)
        }
    }
}

pub(crate) fn verify_external(external: &External) -> Result<()> {
    if !external.data.is_absolute() {
        return Err("external path is not absolute".into());
    }
    let metadata = fs::symlink_metadata(&external.data)?;
    if !metadata.file_type().is_dir()
        || metadata.dev() != external.device
        || metadata.ino() != external.inode
        || fs::canonicalize(&external.data)? != external.data
    {
        return Err(
            "external prefix directory was replaced or moved; refusing to modify it".into(),
        );
    }
    Ok(())
}

pub(crate) fn list<T: for<'a> Deserialize<'a>>(dir: &Path, file: &str) -> Result<Vec<T>> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut paths: Vec<_> = fs::read_dir(dir)?
        .map(|e| e.map(|e| e.path()))
        .collect::<io::Result<_>>()?;
    paths.sort();
    paths
        .into_iter()
        .map(|p| read_json(&p.join(file)))
        .collect()
}

pub(crate) fn remove_managed(root: &Path, category: &str, item: &str, marker: &str) -> Result<()> {
    name(item)?;
    let path = root.join(category).join(item);
    if !fs::symlink_metadata(&path)?.file_type().is_dir() {
        return Err("managed item is not a directory".into());
    }
    let value: serde_json::Value = read_json(&path.join(marker))?;
    if value.get("name").and_then(|v| v.as_str()) != Some(item) {
        return Err("managed item metadata does not match its name".into());
    }
    paths::ensure_no_mounts(&path)?;
    fs::remove_dir_all(path)?;
    Ok(())
}

fn lock_root(root: &Path) -> Result<fs::File> {
    fs::create_dir_all(root)?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(root.join(".lock"))?;
    // The file descriptor holds the advisory lock until it is dropped.
    if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX) } != 0 {
        return Err(io::Error::last_os_error().into());
    }
    Ok(lock)
}

pub(crate) fn run() -> Result<()> {
    let cli = Cli::parse();
    let config_path = cli.config;
    let command = match cli.command {
        Commands::Generate { command } => {
            let mut app = Cli::command();
            match command {
                GenerateCommand::Completions { shell } => {
                    clap_complete::generate(shell, &mut app, "prefixnest", &mut io::stdout());
                }
                GenerateCommand::Man => {
                    clap_mangen::Man::new(app).render(&mut io::stdout())?;
                }
            }
            return Ok(());
        }
        Commands::Version { check, prerelease } => {
            println!(
                "{}",
                serde_json::to_string_pretty(&crate::update::version(check, prerelease)?)?
            );
            return Ok(());
        }
        Commands::Upgrade {
            method,
            yes,
            prerelease,
        } => {
            println!(
                "{}",
                serde_json::to_string_pretty(&crate::update::upgrade(method, yes, prerelease)?)?
            );
            return Ok(());
        }
        Commands::Rollback {
            method,
            yes,
            version,
        } => {
            println!(
                "{}",
                serde_json::to_string_pretty(&crate::update::rollback(method, yes, &version)?)?
            );
            return Ok(());
        }
        command => command,
    };
    let root = match cli.data_dir {
        Some(path) => path,
        None => default_dir("XDG_DATA_HOME", ".local/share")?,
    };
    if !root.is_absolute() {
        return Err("data directory must be absolute".into());
    }
    fs::create_dir_all(&root)?;
    let root = fs::canonicalize(root)?;
    let mut context = AppContext {
        lock: Some(lock_root(&root)?),
        root,
        config_path,
    };
    for category in ["bases", "prefixes", "sources", "apps", "locks"] {
        let path = context.root.join(category);
        if !path.exists() {
            fs::create_dir(&path)?;
        }
        if !fs::symlink_metadata(&path)?.file_type().is_dir() {
            return Err(format!("managed directory is not a directory: {}", path.display()).into());
        }
    }
    let is_doctor = matches!(&command, Commands::Doctor);
    let output = commands::dispatch(&mut context, command)?;
    let doctor_failed =
        is_doctor && output.get("status").and_then(serde_json::Value::as_str) == Some("error");
    println!("{}", serde_json::to_string_pretty(&output)?);
    if doctor_failed {
        return Err("doctor found failed checks".into());
    }
    Ok(())
}
