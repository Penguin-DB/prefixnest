use crate::app::{list, AppContext, Prefix, Result};
use crate::cli::DesktopCommand;
use crate::operations;
use serde_json::{json, Value};
use std::ffi::OsString;
use std::fs;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::process::Command;

pub(super) fn run(context: &mut AppContext, command: DesktopCommand) -> Result<Value> {
    match command {
        DesktopCommand::Install { prefix, replace } => install(context, prefix.as_deref(), replace),
        DesktopCommand::Open { prefix, file } => open(context, prefix, &file),
    }
}

fn desktop_arg(value: &std::ffi::OsStr) -> Result<String> {
    let value = value.to_str().ok_or("desktop entry paths must be UTF-8")?;
    if value.contains(['\n', '\r', '\0']) {
        return Err("desktop entry argument contains a newline or NUL".into());
    }
    let mut result = String::from("\"");
    for character in value.chars() {
        match character {
            '%' => result.push_str("%%"),
            '"' | '\\' | '`' | '$' => {
                result.push('\\');
                result.push(character);
            }
            _ => result.push(character),
        }
    }
    result.push('"');
    Ok(result)
}

fn applications_dir() -> Result<PathBuf> {
    let data = match std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        Some(path) => PathBuf::from(path),
        None => {
            PathBuf::from(std::env::var_os("HOME").ok_or("HOME is not set")?).join(".local/share")
        }
    };
    if !data.is_absolute() {
        return Err("desktop data directory must be absolute".into());
    }
    Ok(data.join("applications"))
}

fn install(context: &AppContext, prefix: Option<&str>, replace: bool) -> Result<Value> {
    if let Some(prefix) = prefix {
        operations::prefix(&context.root, prefix)?;
    }
    let executable = std::env::current_exe()?;
    let mut args = vec![
        desktop_arg(executable.as_os_str())?,
        "--data-dir".into(),
        desktop_arg(context.root.as_os_str())?,
    ];
    if let Some(config) = &context.config_path {
        let config = fs::canonicalize(config)?;
        args.push("--config".into());
        args.push(desktop_arg(config.as_os_str())?);
    }
    args.extend(["desktop".into(), "open".into()]);
    if let Some(prefix) = prefix {
        args.extend(["--prefix".into(), desktop_arg(prefix.as_ref())?]);
    }
    args.extend(["--".into(), "%f".into()]);
    let content = format!(
        "[Desktop Entry]\nType=Application\nName=PrefixNest Windows program\nExec={}\nTerminal=true\nNoDisplay=false\nMimeType=application/vnd.microsoft.portable-executable;application/x-ms-dos-executable;application/x-msdownload;application/x-msi;\n",
        args.join(" ")
    );
    let directory = applications_dir()?;
    fs::create_dir_all(&directory)?;
    let destination = directory.join("prefixnest.desktop");
    let mut temp = tempfile::NamedTempFile::new_in(&directory)?;
    use std::io::Write;
    temp.write_all(content.as_bytes())?;
    temp.as_file().sync_all()?;
    if replace {
        let existing = fs::symlink_metadata(&destination)?;
        if !existing.file_type().is_file() {
            return Err("desktop entry must be a regular file, not a symlink".into());
        }
        temp.persist(&destination)?;
    } else {
        temp.persist_noclobber(&destination)?;
    }
    let status = Command::new("update-desktop-database")
        .arg(&directory)
        .status()
        .map_err(|error| {
            format!(
                "desktop entry was written to {}; failed to start update-desktop-database: {error}",
                destination.display()
            )
        })?;
    if !status.success() {
        return Err(format!(
            "desktop entry was written to {}; update-desktop-database failed: {status}",
            destination.display()
        )
        .into());
    }
    Ok(json!({
        "desktop_entry": destination,
        "prefix": prefix,
        "message": "Choose PrefixNest in your file manager's Open With settings; default associations were not changed"
    }))
}

fn select_prefix(context: &mut AppContext) -> Result<String> {
    let prefixes = list::<Prefix>(&context.root.join("prefixes"), "prefix.json")?;
    if prefixes.is_empty() {
        return Err("no prefixes available; create a prefix first".into());
    }
    let mut command = Command::new("zenity");
    command.args([
        "--list",
        "--title=PrefixNest",
        "--text=Select a prefix for this Windows program",
        "--column=Prefix",
    ]);
    for prefix in prefixes {
        command.arg(prefix.name);
    }
    drop(context.lock.take());
    let output = command
        .output()
        .map_err(|error| format!("cannot start zenity for prefix selection: {error}"))?;
    if !output.status.success() {
        return Err(format!("prefix selection cancelled or failed: {}", output.status).into());
    }
    let selected = String::from_utf8(output.stdout)?;
    let selected = selected.trim_end_matches(['\n', '\r']);
    crate::app::name(selected)?;
    context.lock = Some(crate::app::lock_root(&context.root)?);
    Ok(selected.to_owned())
}

fn msi_path(prefix: &Path, file: &Path) -> Result<OsString> {
    let drive = fs::canonicalize(prefix.join("dosdevices/z:"))?;
    if drive != Path::new("/") {
        return Err("MSI files require prefix drive Z: to point to /".into());
    }
    if file.as_os_str().as_bytes().contains(&b'\\') {
        return Err("MSI path cannot contain a backslash".into());
    }
    let mut bytes = b"Z:".to_vec();
    bytes.extend(
        file.as_os_str()
            .as_bytes()
            .iter()
            .map(|b| if *b == b'/' { b'\\' } else { *b }),
    );
    Ok(OsString::from_vec(bytes))
}

fn open(context: &mut AppContext, prefix: Option<String>, file: &Path) -> Result<Value> {
    let file = fs::canonicalize(file)?;
    if !fs::metadata(&file)?.is_file() {
        return Err("Windows program must be a regular file".into());
    }
    let extension = file
        .extension()
        .and_then(|value| value.to_str())
        .ok_or("expected an EXE or MSI file")?;
    if !extension.eq_ignore_ascii_case("exe") && !extension.eq_ignore_ascii_case("msi") {
        return Err("only EXE and MSI files are supported".into());
    }
    let prefix = match prefix {
        Some(prefix) => prefix,
        None => select_prefix(context)?,
    };
    let target = operations::prefix(&context.root, &prefix)?;
    let _lock = operations::lock_running(&context.root, &prefix)?;
    let (program, args) = if extension.eq_ignore_ascii_case("msi") {
        (
            OsString::from("msiexec.exe"),
            vec![OsString::from("/i"), msi_path(&target.path, &file)?],
        )
    } else {
        (file.as_os_str().to_owned(), Vec::new())
    };
    drop(context.lock.take());
    operations::run_program(&target, &program, &args, file.parent())?;
    Ok(json!({ "prefix": prefix, "file": file, "completed": true }))
}

#[cfg(test)]
#[path = "../../../tests/unit/desktop.rs"]
mod tests;
