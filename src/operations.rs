use crate::app::{name, read_json, validate_prefix, verify_external, write_json};
use crate::app::{Base, Prefix, Result};
use crate::paths;
use clap::Subcommand;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::fd::{AsFd, AsRawFd};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Subcommand)]
pub enum AppCommand {
    /// Run an installer and list executable candidates inside the prefix.
    Install {
        prefix: String,
        installer: PathBuf,
        #[arg(last = true)]
        args: Vec<OsString>,
    },
    /// List executable candidates inside the prefix's drive_c.
    Discover { prefix: String },
    /// Register a selected executable, relative to drive_c.
    Add {
        name: String,
        #[arg(long)]
        prefix: String,
        #[arg(long)]
        exe: PathBuf,
    },
    /// List registered applications.
    List,
    /// Launch a registered application.
    Run {
        name: String,
        #[arg(last = true)]
        args: Vec<OsString>,
    },
    /// Unregister an application without deleting its files.
    Remove { name: String },
}

#[derive(Serialize, Deserialize)]
struct App {
    name: String,
    prefix: String,
    exe: PathBuf,
}

pub fn lock_target(root: &Path, category: &str, name: &str) -> Result<File> {
    lock(root, category, name, libc::LOCK_EX)
}

pub fn lock_running(root: &Path, name: &str) -> Result<File> {
    lock(root, "prefix", name, libc::LOCK_SH)
}

fn lock(root: &Path, category: &str, name: &str, mode: i32) -> Result<File> {
    let path = root.join("locks").join(format!("{category}-{name}.lock"));
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)?;
    if unsafe { libc::flock(file.as_raw_fd(), mode | libc::LOCK_NB) } != 0 {
        let error = io::Error::last_os_error();
        if error.kind() == io::ErrorKind::WouldBlock {
            return Err(
                format!("{category} {name} is in use by another PrefixNest operation").into(),
            );
        }
        return Err(error.into());
    }
    Ok(file)
}

fn directory(path: &Path) -> Result<()> {
    if !fs::symlink_metadata(path)?.file_type().is_dir() {
        return Err(format!("not a directory: {}", path.display()).into());
    }
    Ok(())
}

pub fn prefix(root: &Path, key: &str) -> Result<Prefix> {
    name(key)?;
    let dir = root.join("prefixes").join(key);
    directory(&dir)?;
    let prefix: Prefix = read_json(&dir.join("prefix.json"))?;
    let data = if let Some(external) = &prefix.external {
        if paths::new_external_path(&external.data, root)? != external.data {
            return Err("invalid external prefix location".into());
        }
        verify_external(external)?;
        external.data.clone()
    } else {
        dir.join("data")
    };
    if prefix.name != key || validate_prefix(&data, &prefix.kind)? != prefix.path {
        return Err("prefix metadata does not match its managed location".into());
    }
    Ok(prefix)
}

pub fn base(root: &Path, key: &str) -> Result<Prefix> {
    name(key)?;
    let dir = root.join("bases").join(key);
    directory(&dir)?;
    let base: Base = read_json(&dir.join("base.json"))?;
    if base.name != key {
        return Err("base metadata does not match its name".into());
    }
    let path = validate_prefix(&dir.join("data"), &base.kind)?;
    Ok(Prefix {
        name: key.into(),
        base: key.into(),
        kind: base.kind,
        path,
        runner: base.runner,
        steam_path: base.steam_path,
        external: None,
    })
}

pub fn run_program(
    target: &Prefix,
    program: &OsStr,
    args: &[OsString],
    cwd: Option<&Path>,
) -> Result<()> {
    let mut command = Command::new(&target.runner);
    match target.kind.as_str() {
        "wine" => {
            command
                .env("WINEPREFIX", &target.path)
                .env_remove("STEAM_COMPAT_DATA_PATH")
                .env_remove("STEAM_COMPAT_CLIENT_INSTALL_PATH");
        }
        "proton" => {
            let data = target
                .path
                .parent()
                .ok_or("Proton prefix has no compatibility data directory")?;
            command
                .arg("run")
                .env_remove("WINEPREFIX")
                .env("STEAM_COMPAT_DATA_PATH", data)
                .env(
                    "STEAM_COMPAT_CLIENT_INSTALL_PATH",
                    target.steam_path.as_ref().ok_or("missing Steam path")?,
                );
        }
        _ => return Err("invalid runner kind".into()),
    }
    if let Some(cwd) = cwd {
        command.current_dir(cwd);
    }
    let status = command
        .arg(program)
        .args(args)
        .stdout(Stdio::from(io::stderr().as_fd().try_clone_to_owned()?))
        .status()?;
    if !status.success() {
        return Err(
            format!("runner failed: {status}; prefix changes may have been retained").into(),
        );
    }
    Ok(())
}

pub fn configure(target: &Prefix) -> Result<()> {
    let program = if target.kind == "proton" {
        "winecfg.exe"
    } else {
        "winecfg"
    };
    run_program(target, program.as_ref(), &[], None)
}

pub fn install_components(
    target: &Prefix,
    components: &[String],
    steam_app_id: Option<u32>,
    proton_version: Option<&str>,
) -> Result<Value> {
    let mut command;
    let _wrapper = match target.kind.as_str() {
        "wine" => {
            if steam_app_id.is_some() || proton_version.is_some() {
                return Err("Steam app ID and Proton version are only valid for Proton".into());
            }
            command = Command::new("winetricks");
            command
                .args(components)
                .env("WINEPREFIX", &target.path)
                .env("WINE", &target.runner)
                .env("WINESERVER", crate::wineserver_path(&target.runner, false)?)
                .env_remove("STEAM_COMPAT_DATA_PATH")
                .env_remove("STEAM_COMPAT_CLIENT_INSTALL_PATH");
            None
        }
        "proton" => {
            let app_id = steam_app_id
                .filter(|id| *id != 0)
                .ok_or("Proton requires --steam-app-id for an installed Steam app")?;
            let version = proton_version
                .filter(|v| !v.is_empty())
                .ok_or("Proton requires --proton-version matching the Steam tool name")?;
            let runner_dir = target
                .runner
                .parent()
                .ok_or("Proton runner has no parent")?;
            let compat = target
                .path
                .parent()
                .ok_or("Proton prefix has no compatibility data directory")?;
            let steam = target.steam_path.as_ref().ok_or("missing Steam path")?;
            let wrapper = tempfile::tempdir()?;
            let script = wrapper.path().join("winetricks");
            fs::write(&script, b"#!/bin/sh\nif ! [ \"$PROTON_PATH\" -ef \"$PREFIXNEST_EXPECTED_PROTON_DIR\" ] || ! [ \"$WINEPREFIX\" -ef \"$PREFIXNEST_EXPECTED_PREFIX\" ]; then\n  echo 'PrefixNest: Protontricks selected a different runner or prefix; refusing to run Winetricks' >&2\n  exit 1\nfi\nexec winetricks \"$@\"\n")?;
            fs::set_permissions(&script, fs::Permissions::from_mode(0o700))?;
            command = Command::new("protontricks");
            command
                .arg("--no-background-wineserver")
                .arg(app_id.to_string())
                .args(components)
                .env("STEAM_DIR", steam)
                .env("STEAM_COMPAT_DATA_PATH", compat)
                .env("PROTON_VERSION", version)
                .env("WINETRICKS", &script)
                .env("PREFIXNEST_EXPECTED_PROTON_DIR", runner_dir)
                .env("PREFIXNEST_EXPECTED_PREFIX", &target.path)
                .env_remove("WINE")
                .env_remove("WINESERVER")
                .env_remove("WINEPREFIX");
            Some(wrapper)
        }
        _ => return Err("invalid runner kind".into()),
    };
    let status = command
        .stdout(Stdio::from(io::stderr().as_fd().try_clone_to_owned()?))
        .status()
        .map_err(|error| format!("could not start dependency tool: {error}"))?;
    if !status.success() {
        return Err(format!(
            "dependency installation failed: {status}; prefix changes may have been retained"
        )
        .into());
    }
    wait_for_wine(target)?;
    Ok(json!({ "target": target.name, "components": components }))
}

fn executable(target: &Prefix, relative: &Path) -> Result<PathBuf> {
    if relative.as_os_str().is_empty()
        || relative
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err("executable path must be relative to drive_c without '..'".into());
    }
    let drive = fs::canonicalize(target.path.join("drive_c"))?;
    let path = fs::canonicalize(drive.join(relative))?;
    if !path.starts_with(&drive) || !path.is_file() {
        return Err("executable must be a file inside drive_c".into());
    }
    Ok(path)
}

fn candidates(target: &Prefix) -> Result<Vec<String>> {
    let drive = target.path.join("drive_c");
    let root = fs::metadata(&drive)?;
    let mut pending = vec![(PathBuf::new(), vec![(root.dev(), root.ino())])];
    let mut result = Vec::new();
    while let Some((relative, ancestors)) = pending.pop() {
        for entry in fs::read_dir(drive.join(&relative))? {
            let entry = entry?;
            let path = relative.join(entry.file_name());
            let kind = entry.file_type()?;
            if kind.is_dir() {
                if relative.as_os_str().is_empty()
                    && entry.file_name().eq_ignore_ascii_case("windows")
                {
                    continue;
                }
                let metadata = entry.metadata()?;
                let identity = (metadata.dev(), metadata.ino());
                if ancestors.contains(&identity) {
                    return Err(format!(
                        "directory cycle while searching {}",
                        drive.join(path).display()
                    )
                    .into());
                }
                let mut next_ancestors = ancestors.clone();
                next_ancestors.push(identity);
                pending.push((path, next_ancestors));
            } else if kind.is_file()
                && path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
            {
                result.push(
                    path.to_str()
                        .ok_or("executable path is not valid UTF-8 and cannot be returned as JSON")?
                        .to_owned(),
                );
            }
        }
    }
    result.sort();
    Ok(result)
}

fn apps(root: &Path) -> Result<Vec<App>> {
    crate::list(&root.join("apps"), "app.json")
}

pub fn has_apps(root: &Path, prefix: &str) -> Result<bool> {
    Ok(apps(root)?.iter().any(|app| app.prefix == prefix))
}

fn wait_for_wine(target: &Prefix) -> Result<()> {
    let status = Command::new(crate::wineserver_path(
        &target.runner,
        target.kind == "proton",
    )?)
    .arg("-w")
    .env("WINEPREFIX", &target.path)
    .stdout(Stdio::from(io::stderr().as_fd().try_clone_to_owned()?))
    .status()?;
    if !status.success() {
        return Err(format!(
            "waiting for Wine processes failed: {status}; prefix changes may have been retained"
        )
        .into());
    }
    Ok(())
}

pub fn app_command(root: &Path, command: AppCommand, lock: &mut Option<File>) -> Result<Value> {
    match command {
        AppCommand::Install {
            prefix: key,
            installer,
            args,
        } => {
            let target = prefix(root, &key)?;
            let _target_lock = lock_target(root, "prefix", &key)?;
            crate::check_prefix_stopped(&target)?;
            let installer = fs::canonicalize(installer)?;
            if !installer.is_file() {
                return Err("installer must be a file".into());
            }
            drop(lock.take());
            run_program(&target, installer.as_os_str(), &args, installer.parent())?;
            wait_for_wine(&target)?;
            Ok(json!({ "prefix": key, "candidates": candidates(&target)? }))
        }

        AppCommand::Discover { prefix: key } => {
            let target = prefix(root, &key)?;
            let _target_lock = lock_target(root, "prefix", &key)?;
            drop(lock.take());
            Ok(json!({ "prefix": key, "candidates": candidates(&target)? }))
        }
        AppCommand::Add {
            name: key,
            prefix: prefix_name,
            exe,
        } => {
            name(&key)?;
            let target = prefix(root, &prefix_name)?;
            let _target_lock = lock_target(root, "prefix", &prefix_name)?;
            executable(&target, &exe)?;
            let dir = root.join("apps").join(&key);
            fs::create_dir(&dir)?;
            let app = App {
                name: key,
                prefix: prefix_name,
                exe,
            };
            crate::cleanup_on_error(write_json(&dir.join("app.json"), &app), &dir)?;
            Ok(serde_json::to_value(app)?)
        }
        AppCommand::List => Ok(serde_json::to_value(apps(root)?)?),
        AppCommand::Run { name: key, args } => {
            name(&key)?;
            let dir = root.join("apps").join(&key);
            directory(&dir)?;
            let app: App = read_json(&dir.join("app.json"))?;
            if app.name != key {
                return Err("application metadata does not match its name".into());
            }
            let target = prefix(root, &app.prefix)?;
            let _target_lock = lock_running(root, &app.prefix)?;
            let path = executable(&target, &app.exe)?;
            drop(lock.take());
            run_program(&target, path.as_os_str(), &args, path.parent())?;
            Ok(json!({ "app": key, "completed": true }))
        }
        AppCommand::Remove { name: key } => {
            name(&key)?;
            crate::remove_managed(root, "apps", &key, "app.json")?;
            Ok(json!({ "removed": key }))
        }
    }
}
