use super::{AppContext, Result};
use crate::app::{config_file, validate_prefix};
use crate::source::{self, Config, Source, SourceKind};
use crate::{app::Prefix, operations};
use serde::Serialize;
use serde_json::{json, Value};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

#[derive(Serialize)]
struct Check {
    name: String,
    status: &'static str,
    message: String,
}

fn check(name: impl Into<String>, status: &'static str, message: impl Into<String>) -> Check {
    Check {
        name: name.into(),
        status,
        message: message.into(),
    }
}

pub(super) fn run(context: &AppContext) -> Result<Value> {
    let mut checks = vec![check_reflinks(&context.root), check_mountinfo()];
    inspect_config(context, &mut checks);
    inspect_prefixes(context, &mut checks)?;

    let status = if checks.iter().any(|check| check.status == "error") {
        "error"
    } else if checks.iter().any(|check| check.status == "warning") {
        "warning"
    } else {
        "ok"
    };
    Ok(json!({ "status": status, "checks": checks }))
}

fn inspect_prefixes(context: &AppContext, checks: &mut Vec<Check>) -> Result<()> {
    let directory = context.root.join("prefixes");
    let mut entries: Vec<_> = fs::read_dir(&directory)?.collect::<std::io::Result<_>>()?;
    entries.sort_by_key(|entry| entry.file_name());

    for entry in entries {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            checks.push(check(
                "managed-prefix",
                "error",
                "prefix directory name is not valid UTF-8",
            ));
            continue;
        };
        match operations::prefix(&context.root, &name) {
            Ok(prefix) => inspect_prefix_runner(&name, &prefix, checks),
            Err(error) => checks.push(check(
                format!("prefix:{name}"),
                "error",
                format!("prefix metadata or data is invalid: {error}"),
            )),
        }
    }
    Ok(())
}

fn inspect_prefix_runner(name: &str, prefix: &Prefix, checks: &mut Vec<Check>) {
    checks.push(check(
        format!("prefix:{name}"),
        "ok",
        format!("{} prefix data and metadata are valid", prefix.kind),
    ));
    checks.push(check_executable(
        format!("prefix:{name}:runner"),
        &prefix.runner,
    ));

    match crate::wineserver_path(&prefix.runner, prefix.kind == "proton") {
        Ok(path) => checks.push(check_executable(format!("prefix:{name}:wineserver"), &path)),
        Err(error) => checks.push(check(
            format!("prefix:{name}:wineserver"),
            "error",
            error.to_string(),
        )),
    }

    if prefix.kind == "proton" {
        match prefix.steam_path.as_deref() {
            Some(path) if path.is_dir() => checks.push(check(
                format!("prefix:{name}:steam"),
                "ok",
                format!("Steam path is available at {}", path.display()),
            )),
            Some(path) => checks.push(check(
                format!("prefix:{name}:steam"),
                "error",
                format!(
                    "Steam path is missing or not a directory: {}",
                    path.display()
                ),
            )),
            None => checks.push(check(
                format!("prefix:{name}:steam"),
                "error",
                "Proton prefix has no configured Steam path",
            )),
        }
    }
}

fn check_executable(name: String, path: &Path) -> Check {
    match fs::metadata(path) {
        Ok(metadata) if metadata.is_file() && metadata.permissions().mode() & 0o111 != 0 => check(
            name,
            "ok",
            format!("executable is available at {}", path.display()),
        ),
        Ok(_) => check(
            name,
            "error",
            format!("not an executable file: {}", path.display()),
        ),
        Err(error) => check(
            name,
            "error",
            format!("cannot inspect {}: {error}", path.display()),
        ),
    }
}

fn check_reflinks(root: &Path) -> Check {
    let result = (|| -> Result<()> {
        let temp = tempfile::tempdir_in(root)?;
        let source = temp.path().join("source");
        let clone = temp.path().join("clone");
        fs::write(&source, b"PrefixNest reflink probe")?;
        let output = Command::new("cp")
            .args(["--reflink=always", "--"])
            .arg(&source)
            .arg(&clone)
            .output()?;
        if !output.status.success() {
            let detail = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            return Err(if detail.is_empty() {
                format!("GNU cp failed with {}", output.status).into()
            } else {
                format!("GNU cp failed: {detail}").into()
            });
        }
        if fs::read(&clone)? != b"PrefixNest reflink probe" {
            return Err("reflink probe produced unexpected file contents".into());
        }
        Ok(())
    })();

    match result {
        Ok(()) => check(
            "data-directory-reflinks",
            "ok",
            format!("GNU cp can create reflinks on {}", root.display()),
        ),
        Err(error) => check(
            "data-directory-reflinks",
            "error",
            format!("reflinks are unavailable on {}: {error}", root.display()),
        ),
    }
}

fn check_mountinfo() -> Check {
    match fs::read("/proc/self/mountinfo") {
        Ok(contents) if !contents.is_empty() => check(
            "mount-information",
            "ok",
            "Linux mount information is available for safe removal checks",
        ),
        Ok(_) => check(
            "mount-information",
            "error",
            "/proc/self/mountinfo is empty",
        ),
        Err(error) => check(
            "mount-information",
            "error",
            format!("cannot read /proc/self/mountinfo: {error}"),
        ),
    }
}

fn inspect_config(context: &AppContext, checks: &mut Vec<Check>) {
    let path = match config_file(context.config_path.clone()) {
        Ok(path) => path,
        Err(error) => {
            checks.push(check("configuration", "error", error.to_string()));
            return;
        }
    };
    match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.file_type().is_file() => {}
        Ok(_) => {
            checks.push(check(
                "configuration",
                "error",
                format!("{} is not a regular file", path.display()),
            ));
            return;
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            checks.push(check(
                "configuration",
                "warning",
                format!(
                    "no source configuration exists at {}; add a Wine or Proton source to get started",
                    path.display()
                ),
            ));
            return;
        }
        Err(error) => {
            checks.push(check(
                "configuration",
                "error",
                format!("cannot inspect {}: {error}", path.display()),
            ));
            return;
        }
    }

    let config = match source::load(&path) {
        Ok(config) => config,
        Err(error) => {
            checks.push(check(
                "configuration",
                "error",
                format!("cannot read {}: {error}", path.display()),
            ));
            return;
        }
    };
    if config.initialization_timeout_seconds == 0 {
        checks.push(check(
            "configuration-timeout",
            "error",
            "initialization_timeout_seconds must be greater than zero",
        ));
    }
    if config.sources.is_empty() {
        checks.push(check(
            "runner-sources",
            "warning",
            "no runner sources are configured yet",
        ));
        return;
    }

    let mut has_wine = false;
    let mut has_proton = false;
    for (name, configured) in &config.sources {
        let current = check_source(name, configured, &config, context);
        has_wine |= matches!(configured.kind, SourceKind::Wine);
        has_proton |= matches!(configured.kind, SourceKind::Proton);
        checks.push(current);
    }
    if has_wine || has_proton {
        checks.push(check_optional_tool(
            "winetricks",
            "Winetricks is needed only for component installation",
        ));
    }
    if has_proton {
        checks.push(check_optional_tool(
            "protontricks",
            "Protontricks is needed only for Proton component installation",
        ));
    }
}

fn check_source(name: &str, configured: &Source, config: &Config, context: &AppContext) -> Check {
    let check_name = format!("source:{name}");
    if let Err(error) = source::validate_location(configured) {
        return check(check_name, "error", error.to_string());
    }

    match configured.kind {
        SourceKind::Wine => {
            if configured.runner.is_some() || configured.steam_path.is_some() {
                return check(
                    check_name,
                    "error",
                    "Wine runner sources cannot set runner or steam_path",
                );
            }
            check_runner_file(name, configured, context)
        }
        SourceKind::Proton => {
            if configured.runner.is_some() {
                return check(
                    check_name,
                    "error",
                    "Proton runner sources cannot set runner",
                );
            }
            let Some(steam_path) = configured.steam_path.as_deref() else {
                return check(check_name, "error", "Proton source requires steam_path");
            };
            if !steam_path.is_absolute() || !steam_path.is_dir() {
                return check(
                    check_name,
                    "error",
                    format!(
                        "Steam path is missing or not a directory: {}",
                        steam_path.display()
                    ),
                );
            }
            check_runner_file(name, configured, context)
        }
        SourceKind::WineBase | SourceKind::ProtonBase => {
            if configured.steam_path.is_some() {
                return check(
                    check_name,
                    "error",
                    "prepared base sources cannot set steam_path",
                );
            }
            let Some(runner_name) = configured.runner.as_deref() else {
                return check(check_name, "error", "prepared base source requires runner");
            };
            let Some(runner) = config.sources.get(runner_name) else {
                return check(
                    check_name,
                    "error",
                    format!("configured runner source does not exist: {runner_name}"),
                );
            };
            let expected = match configured.kind {
                SourceKind::WineBase => SourceKind::Wine,
                SourceKind::ProtonBase => SourceKind::Proton,
                _ => unreachable!(),
            };
            if runner.kind != expected {
                return check(
                    check_name,
                    "error",
                    format!("runner source {runner_name} has an incompatible kind"),
                );
            }
            check_prepared_base(name, configured, context)
        }
    }
}

fn check_runner_file(name: &str, configured: &Source, context: &AppContext) -> Check {
    if configured.url.is_some() {
        return check(
            format!("source:{name}"),
            "warning",
            "pinned runner archive will be downloaded and checked when a base is created",
        );
    }
    let resolved = source::resolve(configured, &context.root.join("sources"));
    match resolved {
        Ok(path) => match fs::metadata(&path) {
            Ok(metadata) if metadata.is_file() && metadata.permissions().mode() & 0o111 != 0 => {
                check(
                    format!("source:{name}"),
                    "ok",
                    format!("runner is an executable file at {}", path.display()),
                )
            }
            Ok(_) => check(
                format!("source:{name}"),
                "error",
                format!("runner is not an executable file: {}", path.display()),
            ),
            Err(error) => check(
                format!("source:{name}"),
                "error",
                format!("cannot inspect runner {}: {error}", path.display()),
            ),
        },
        Err(error) => check(
            format!("source:{name}"),
            "error",
            format!("cannot resolve runner source: {error}"),
        ),
    }
}

fn check_prepared_base(name: &str, configured: &Source, context: &AppContext) -> Check {
    if configured.url.is_some() {
        return check(
            format!("source:{name}"),
            "warning",
            "prepared base archive will be downloaded and checked when the base is created",
        );
    }
    let resolved = source::resolve(configured, &context.root.join("sources"));
    let kind = if configured.kind == SourceKind::WineBase {
        "wine"
    } else {
        "proton"
    };
    match resolved {
        Ok(path) => match validate_prefix(&path, kind) {
            Ok(_) => check(
                format!("source:{name}"),
                "ok",
                format!("prepared {kind} base structure is valid"),
            ),
            Err(error) => check(
                format!("source:{name}"),
                "error",
                format!("invalid prepared base {}: {error}", path.display()),
            ),
        },
        Err(error) => check(
            format!("source:{name}"),
            "error",
            format!("cannot resolve prepared base source: {error}"),
        ),
    }
}

fn check_optional_tool(name: &str, message: &str) -> Check {
    let found = std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|directory| {
            fs::metadata(directory.join(name)).is_ok_and(|metadata| {
                metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
            })
        })
    });
    if found {
        check(
            format!("tool:{name}"),
            "ok",
            format!("{name} is available on PATH"),
        )
    } else {
        check(
            format!("tool:{name}"),
            "warning",
            format!("{name} is not on PATH; {message}"),
        )
    }
}
