mod catalog;
mod config;
mod operations;
mod paths;
mod source;

use clap::{Args, CommandFactory, Parser, Subcommand};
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

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Parser)]
#[command(version, about = "Manage space-efficient Wine and Proton prefixes")]
struct Cli {
    /// JSON configuration file.
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    /// Managed data directory, on a reflink-capable filesystem.
    #[arg(long, global = true)]
    data_dir: Option<PathBuf>,
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Browse published runner releases and register pinned assets.
    Catalog {
        #[command(subcommand)]
        command: CatalogCommand,
    },
    /// Manage configured sources without downloading them.
    Source {
        #[command(subcommand)]
        command: SourceCommand,
    },
    Base {
        #[command(subcommand)]
        command: BaseCommand,
    },
    Prefix {
        #[command(subcommand)]
        command: PrefixCommand,
    },
    /// Install, register and launch applications.
    App {
        #[command(subcommand)]
        command: operations::AppCommand,
    },
    /// Generate shell completions or a man page.
    Generate {
        #[command(subcommand)]
        command: GenerateCommand,
    },
}

#[derive(Subcommand)]
enum GenerateCommand {
    /// Print shell completions to stdout.
    Completions {
        #[arg(value_enum)]
        shell: clap_complete::Shell,
    },
    /// Print the man page to stdout.
    Man,
}

#[derive(Subcommand)]
enum CatalogCommand {
    /// List one page of releases.
    List {
        #[arg(value_enum)]
        family: catalog::Family,
        #[arg(long, default_value_t = 1)]
        page: u32,
    },
    /// Add a specific release asset to the source configuration.
    Add {
        name: String,
        #[arg(long, value_enum)]
        family: catalog::Family,
        #[arg(long)]
        tag: String,
        #[arg(long)]
        asset: String,
        #[arg(long)]
        subpath: PathBuf,
        #[arg(long)]
        steam_path: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum SourceCommand {
    /// List configured sources.
    List,
    /// Add a source without replacing an existing entry.
    Add(SourceArgs),
    /// Remove a source from the configuration (not downloaded files).
    Remove { name: String },
}

#[derive(Args)]
struct SourceArgs {
    name: String,
    #[arg(long, value_enum)]
    kind: SourceKind,
    #[arg(long, conflicts_with = "url")]
    path: Option<PathBuf>,
    #[arg(long, conflicts_with = "path")]
    url: Option<String>,
    #[arg(long)]
    sha256: Option<String>,
    #[arg(long)]
    subpath: Option<PathBuf>,
    #[arg(long)]
    runner: Option<String>,
    #[arg(long)]
    steam_path: Option<PathBuf>,
}

#[derive(Subcommand)]
enum BaseCommand {
    /// Initialize or import a base from a configured source.
    Create {
        name: String,
        #[arg(long)]
        source: String,
    },
    /// List managed bases.
    List,
    /// Install Winetricks components into a reusable base.
    Install {
        name: String,
        /// Steam app ID used by Protontricks to select a Steam runtime.
        #[arg(long)]
        steam_app_id: Option<u32>,
        /// Exact Proton tool name known to Steam.
        #[arg(long)]
        proton_version: Option<String>,
        #[arg(required = true, num_args = 1..)]
        components: Vec<String>,
    },
    /// Open Wine configuration for a reusable base.
    Configure { name: String },
    /// Remove an unused base.
    Remove {
        name: String,
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand)]
enum PrefixCommand {
    /// Create an isolated reflink clone of a base.
    Create {
        name: String,
        #[arg(long)]
        base: String,
        /// New directory for Wine prefix or Proton compatibility data.
        #[arg(long)]
        path: Option<PathBuf>,
    },
    /// List managed prefixes.
    List,
    /// Run a Windows program or command in a prefix.
    Run {
        name: String,
        program: std::ffi::OsString,
        #[arg(last = true)]
        args: Vec<std::ffi::OsString>,
    },
    /// Open Wine configuration for a prefix.
    Configure { name: String },
    /// Install Winetricks components into a prefix.
    Install {
        name: String,
        #[arg(long)]
        steam_app_id: Option<u32>,
        #[arg(long)]
        proton_version: Option<String>,
        #[arg(required = true, num_args = 1..)]
        components: Vec<String>,
    },
    /// Remove a prefix; external files are kept unless --delete-files is given.
    Remove {
        name: String,
        #[arg(long)]
        yes: bool,
        /// Also delete an external prefix's files.
        #[arg(long)]
        delete_files: bool,
    },
}

#[derive(Serialize, Deserialize)]
struct Base {
    name: String,
    kind: String,
    source: String,
    source_sha256: Option<String>,
    runner_source: String,
    runner_sha256: Option<String>,
    runner: PathBuf,
    steam_path: Option<PathBuf>,
}

#[derive(Serialize, Deserialize)]
struct Prefix {
    name: String,
    base: String,
    kind: String,
    path: PathBuf,
    runner: PathBuf,
    steam_path: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    external: Option<External>,
}

#[derive(Serialize, Deserialize)]
struct External {
    data: PathBuf,
    device: u64,
    inode: u64,
}

fn name(value: &str) -> Result<()> {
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

fn read_json<T: for<'a> Deserialize<'a>>(path: &Path) -> Result<T> {
    if !fs::symlink_metadata(path)?.file_type().is_file() {
        return Err(format!("metadata is not a regular file: {}", path.display()).into());
    }
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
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

fn cleanup_on_error<T>(result: Result<T>, path: &Path) -> Result<T> {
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

fn validate_prefix(data: &Path, kind: &str) -> Result<PathBuf> {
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

fn create_base(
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

fn wineserver_path(runner: &Path, proton: bool) -> Result<PathBuf> {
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

fn check_prefix_stopped(prefix: &Prefix) -> Result<()> {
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

fn create_prefix(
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

fn verify_external(external: &External) -> Result<()> {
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

fn list<T: for<'a> Deserialize<'a>>(dir: &Path, file: &str) -> Result<Vec<T>> {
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

fn remove_managed(root: &Path, category: &str, item: &str, marker: &str) -> Result<()> {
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

fn run() -> Result<()> {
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
    let mut lock = Some(lock_root(&root)?);
    for category in ["bases", "prefixes", "sources", "apps", "locks"] {
        let path = root.join(category);
        if !path.exists() {
            fs::create_dir(&path)?;
        }
        if !fs::symlink_metadata(&path)?.file_type().is_dir() {
            return Err(format!("managed directory is not a directory: {}", path.display()).into());
        }
    }
    let output = match command {
        Commands::Catalog { command } => match command {
            CatalogCommand::List { family, page } => {
                serde_json::to_value(catalog::list(family, page)?)?
            }
            CatalogCommand::Add {
                name,
                family,
                tag,
                asset,
                subpath,
                steam_path,
            } => {
                let source = catalog::source(family, &tag, &asset, subpath, steam_path)?;
                config::add(&config_file(config_path.clone())?, &name, source)?;
                serde_json::json!({ "added": name, "tag": tag, "asset": asset })
            }
        },
        Commands::Source { command } => {
            let path = config_file(config_path.clone())?;
            match command {
                SourceCommand::List => serde_json::to_value(source::load(&path)?.sources)?,
                SourceCommand::Add(args) => {
                    let name = args.name;
                    config::add(
                        &path,
                        &name,
                        Source {
                            kind: args.kind,
                            path: args.path,
                            url: args.url,
                            sha256: args.sha256,
                            subpath: args.subpath.unwrap_or_default(),
                            runner: args.runner,
                            steam_path: args.steam_path,
                        },
                    )?;
                    serde_json::json!({ "added": name })
                }
                SourceCommand::Remove { name } => {
                    config::remove(&path, &name)?;
                    serde_json::json!({ "removed": name })
                }
            }
        }
        Commands::Base {
            command: BaseCommand::Create { name, source },
        } => {
            let config = config_file(config_path.clone())?;
            serde_json::to_value(create_base(&root, &source::load(&config)?, &name, &source)?)?
        }
        Commands::Base {
            command: BaseCommand::List,
        } => serde_json::to_value(list::<Base>(&root.join("bases"), "base.json")?)?,
        Commands::Base {
            command:
                BaseCommand::Install {
                    name,
                    components,
                    steam_app_id,
                    proton_version,
                },
        } => {
            let target = operations::base(&root, &name)?;
            let _target_lock = operations::lock_target(&root, "base", &name)?;
            check_prefix_stopped(&target)?;
            drop(lock.take());
            operations::install_components(
                &target,
                &components,
                steam_app_id,
                proton_version.as_deref(),
            )?
        }
        Commands::Base {
            command: BaseCommand::Configure { name },
        } => {
            let target = operations::base(&root, &name)?;
            let _target_lock = operations::lock_target(&root, "base", &name)?;
            check_prefix_stopped(&target)?;
            drop(lock.take());
            operations::configure(&target)?;
            serde_json::json!({ "base": name, "completed": true })
        }
        Commands::Base {
            command: BaseCommand::Remove { name, yes },
        } => {
            if !yes {
                return Err("removing a base requires --yes".into());
            }
            let prefixes = list::<Prefix>(&root.join("prefixes"), "prefix.json")?;
            if prefixes.iter().any(|prefix| prefix.base == name) {
                return Err("base is still referenced by a managed prefix".into());
            }
            self::name(&name)?;
            let _target_lock = operations::lock_target(&root, "base", &name)?;
            let base_dir = root.join("bases").join(&name);
            if !fs::symlink_metadata(&base_dir)?.file_type().is_dir() {
                return Err("base is not a directory".into());
            }
            let base: Base = read_json(&base_dir.join("base.json"))?;
            if base.name != name || !matches!(base.kind.as_str(), "wine" | "proton") {
                return Err("invalid base metadata".into());
            }
            let data = root.join("bases").join(&name).join("data");
            let path = if base.kind == "proton" {
                data.join("pfx")
            } else {
                data
            };
            check_prefix_stopped(&Prefix {
                name: name.clone(),
                base: name.clone(),
                kind: base.kind,
                path,
                runner: base.runner,
                steam_path: base.steam_path,
                external: None,
            })?;
            remove_managed(&root, "bases", &name, "base.json")?;
            serde_json::json!({ "removed": name })
        }
        Commands::Prefix {
            command: PrefixCommand::Create { name, base, path },
        } => {
            self::name(&base)?;
            let _target_lock = operations::lock_target(&root, "base", &base)?;
            serde_json::to_value(create_prefix(&root, &name, &base, path.as_deref())?)?
        }
        Commands::Prefix {
            command: PrefixCommand::List,
        } => serde_json::to_value(list::<Prefix>(&root.join("prefixes"), "prefix.json")?)?,
        Commands::Prefix {
            command:
                PrefixCommand::Run {
                    name,
                    program,
                    args,
                },
        } => {
            let target = operations::prefix(&root, &name)?;
            let _target_lock = operations::lock_running(&root, &name)?;
            drop(lock.take());
            operations::run_program(&target, &program, &args, None)?;
            serde_json::json!({ "prefix": name, "completed": true })
        }
        Commands::Prefix {
            command: PrefixCommand::Configure { name },
        } => {
            let target = operations::prefix(&root, &name)?;
            let _target_lock = operations::lock_target(&root, "prefix", &name)?;
            drop(lock.take());
            operations::configure(&target)?;
            serde_json::json!({ "prefix": name, "completed": true })
        }
        Commands::Prefix {
            command:
                PrefixCommand::Install {
                    name,
                    components,
                    steam_app_id,
                    proton_version,
                },
        } => {
            let target = operations::prefix(&root, &name)?;
            let _target_lock = operations::lock_target(&root, "prefix", &name)?;
            check_prefix_stopped(&target)?;
            drop(lock.take());
            operations::install_components(
                &target,
                &components,
                steam_app_id,
                proton_version.as_deref(),
            )?
        }
        Commands::App { command } => operations::app_command(&root, command, &mut lock)?,
        Commands::Generate { .. } => {
            return Err("generation command was not handled before initialization".into());
        }
        Commands::Prefix {
            command:
                PrefixCommand::Remove {
                    name,
                    yes,
                    delete_files,
                },
        } => {
            if !yes {
                return Err(
                    "removing a prefix requires --yes; managed prefix files and saves will be deleted"
                        .into(),
                );
            }
            self::name(&name)?;
            let _target_lock = operations::lock_target(&root, "prefix", &name)?;
            if operations::has_apps(&root, &name)? {
                return Err("prefix has registered applications; unregister them first".into());
            }
            let prefix_dir = root.join("prefixes").join(&name);
            if !fs::symlink_metadata(&prefix_dir)?.file_type().is_dir() {
                return Err("prefix is not a directory".into());
            }
            let prefix: Prefix = read_json(&prefix_dir.join("prefix.json"))?;
            let data = prefix
                .external
                .as_ref()
                .map(|external| external.data.clone())
                .unwrap_or_else(|| root.join("prefixes").join(&name).join("data"));
            let expected = match prefix.kind.as_str() {
                "proton" => data.join("pfx"),
                "wine" => data,
                _ => return Err("invalid prefix kind".into()),
            };
            if prefix.name != name || prefix.path != expected {
                return Err("prefix metadata does not match its managed location".into());
            }
            if let Some(external) = &prefix.external {
                if delete_files {
                    if paths::new_external_path(&external.data, &root)? != external.data {
                        return Err("invalid external prefix location".into());
                    }
                    verify_external(external)?;
                    paths::ensure_no_mounts(&external.data)?;
                    check_prefix_stopped(&prefix)?;
                    verify_external(external)?;
                    paths::ensure_no_mounts(&external.data)?;
                    fs::remove_dir_all(&external.data)?;
                }
                remove_managed(&root, "prefixes", &name, "prefix.json").map_err(|error| {
                    format!(
                        "{}; could not remove registration: {error}",
                        if delete_files {
                            "external files deleted"
                        } else {
                            "external files retained"
                        }
                    )
                })?;
                serde_json::json!({ "removed": name, "files_deleted": delete_files })
            } else {
                check_prefix_stopped(&prefix)?;
                remove_managed(&root, "prefixes", &name, "prefix.json")?;
                serde_json::json!({ "removed": name })
            }
        }
    };
    println!("{}", serde_json::to_string_pretty(&output)?);
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("prefixnest: {error}");
        std::process::exit(1);
    }
}
