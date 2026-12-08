use crate::app::{
    check_prefix_stopped, create_prefix, list, read_json, remove_managed, validate_prefix,
    verify_external, write_json, AppContext, Prefix, Result,
};
use crate::cli::PrefixCommand;
use crate::{operations, paths};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs::{self, File};
use std::path::{Path, PathBuf};

const MAX_BACKUP_ENTRIES: u64 = 1_000_000;
const MAX_BACKUP_UNPACKED_BYTES: u64 = 128 * 1024 * 1024 * 1024;

pub(super) fn run(context: &mut AppContext, command: PrefixCommand) -> Result<Value> {
    let root = &context.root;
    match command {
        PrefixCommand::Create { name, base, path } => {
            crate::app::name(&base)?;
            let _target_lock = operations::lock_target(root, "base", &base)?;
            Ok(serde_json::to_value(create_prefix(
                root,
                &name,
                &base,
                path.as_deref(),
            )?)?)
        }
        PrefixCommand::List => Ok(serde_json::to_value(list::<Prefix>(
            &root.join("prefixes"),
            "prefix.json",
        )?)?),
        PrefixCommand::Run {
            name,
            program,
            args,
        } => {
            let target = operations::prefix(root, &name)?;
            let _target_lock = operations::lock_running(root, &name)?;
            drop(context.lock.take());
            operations::run_program(&target, &program, &args, None)?;
            Ok(json!({ "prefix": name, "completed": true }))
        }
        PrefixCommand::Configure { name } => {
            let target = operations::prefix(root, &name)?;
            let _target_lock = operations::lock_target(root, "prefix", &name)?;
            drop(context.lock.take());
            operations::configure(&target)?;
            Ok(json!({ "prefix": name, "completed": true }))
        }
        PrefixCommand::Install {
            name,
            components,
            steam_app_id,
            proton_version,
        } => {
            let target = operations::prefix(root, &name)?;
            let _target_lock = operations::lock_target(root, "prefix", &name)?;
            check_prefix_stopped(&target)?;
            drop(context.lock.take());
            operations::install_components(
                &target,
                &components,
                steam_app_id,
                proton_version.as_deref(),
            )
        }
        PrefixCommand::Remove {
            name,
            yes,
            delete_files,
        } => remove_prefix(context, &name, yes, delete_files),
        PrefixCommand::Backup { name, output } => backup_prefix(context, &name, &output),
        PrefixCommand::Restore { archive, name } => restore_prefix(context, &archive, &name),
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct BackupManifest {
    format_version: u32,
    base: String,
    kind: String,
    runner: PathBuf,
    steam_path: Option<PathBuf>,
}

fn backup_prefix(context: &mut AppContext, name: &str, output: &Path) -> Result<Value> {
    crate::app::name(name)?;
    let root = &context.root;
    let _target_lock = operations::lock_target(root, "prefix", name)?;
    let prefix = operations::prefix(root, name)?;
    if prefix.external.is_some() {
        return Err(
            "backups are supported only for managed prefixes; external prefixes are skipped".into(),
        );
    }
    check_prefix_stopped(&prefix)?;
    let data = root.join("prefixes").join(name).join("data");
    paths::ensure_no_mounts(&data)?;
    validate_backup_tree(&data)?;

    let file_name = output
        .file_name()
        .ok_or("backup path must name a new file")?;
    let output_parent = output
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let parent = fs::canonicalize(output_parent)?;
    let destination = parent.join(file_name);
    let staging = tempfile::NamedTempFile::new_in(&parent)?;
    let manifest = BackupManifest {
        format_version: 1,
        base: prefix.base.clone(),
        kind: prefix.kind.clone(),
        runner: prefix.runner.clone(),
        steam_path: prefix.steam_path.clone(),
    };

    let encoder = zstd::stream::Encoder::new(staging.reopen()?, 3)?;
    let mut archive = tar::Builder::new(encoder);
    let manifest_bytes = serde_json::to_vec_pretty(&manifest)?;
    let mut header = tar::Header::new_gnu();
    header.set_size(manifest_bytes.len() as u64);
    header.set_mode(0o600);
    header.set_cksum();
    archive.append_data(&mut header, "manifest.json", manifest_bytes.as_slice())?;
    archive.follow_symlinks(false);
    archive.append_dir_all("data", &data)?;
    let encoder = archive.into_inner()?;
    let file = encoder.finish()?;
    file.sync_all()?;
    drop(file);
    paths::publish_new(staging.path(), &destination)
        .map_err(|error| format!("cannot publish backup {}: {error}", destination.display()))?;
    staging
        .keep()
        .map_err(|error| format!("backup created but temporary file cleanup failed: {error}"))?;

    Ok(json!({ "prefix": name, "backup": destination }))
}

fn restore_prefix(context: &mut AppContext, archive: &Path, name: &str) -> Result<Value> {
    crate::app::name(name)?;
    let metadata = fs::symlink_metadata(archive)?;
    if !metadata.file_type().is_file() {
        return Err("backup archive must be a regular file, not a symlink".into());
    }

    let root = &context.root;
    let prefixes = root.join("prefixes");
    let destination = prefixes.join(name);
    match fs::symlink_metadata(&destination) {
        Ok(_) => return Err(format!("prefix already exists: {name}").into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    let staging = tempfile::Builder::new()
        .prefix(".prefixnest-restore-")
        .tempdir_in(&prefixes)?;
    let result = (|| {
        crate::source::extract_archive_with_limit(
            File::open(archive)?,
            staging.path(),
            MAX_BACKUP_UNPACKED_BYTES,
        )?;
        let mut has_manifest = false;
        let mut has_data = false;
        for entry in fs::read_dir(staging.path())? {
            let entry = entry?;
            match entry.file_name().to_str() {
                Some("manifest.json")
                    if fs::symlink_metadata(entry.path())?.file_type().is_file() =>
                {
                    has_manifest = true;
                }
                Some("data") if fs::symlink_metadata(entry.path())?.file_type().is_dir() => {
                    has_data = true;
                }
                _ => return Err("backup archive has an unexpected top-level entry".into()),
            }
        }
        if !has_manifest || !has_data {
            return Err("backup archive is missing its manifest or prefix data".into());
        }
        let manifest: BackupManifest = read_json(&staging.path().join("manifest.json"))?;
        if manifest.format_version != 1 {
            return Err(format!(
                "unsupported backup format version: {}",
                manifest.format_version
            )
            .into());
        }
        crate::app::name(&manifest.base)?;
        if !matches!(manifest.kind.as_str(), "wine" | "proton")
            || !manifest.runner.is_absolute()
            || (manifest.kind == "wine" && manifest.steam_path.is_some())
            || (manifest.kind == "proton"
                && !manifest
                    .steam_path
                    .as_ref()
                    .is_some_and(|path| path.is_absolute()))
        {
            return Err("backup contains invalid runner metadata".into());
        }
        let data = staging.path().join("data");
        validate_prefix(&data, &manifest.kind)?;
        let path = if manifest.kind == "proton" {
            destination.join("data/pfx")
        } else {
            destination.join("data")
        };
        let prefix = Prefix {
            name: name.to_owned(),
            base: manifest.base,
            kind: manifest.kind,
            path,
            runner: manifest.runner,
            steam_path: manifest.steam_path,
            external: None,
        };
        fs::remove_file(staging.path().join("manifest.json"))?;
        write_json(&staging.path().join("prefix.json"), &prefix)?;
        paths::publish_new(staging.path(), &destination).map_err(|error| {
            format!("cannot restore prefix {name}; it may already exist: {error}")
        })?;
        Ok(())
    })();

    match result {
        Ok(()) => {
            let _ = staging.keep();
            Ok(json!({ "restored": name, "path": destination }))
        }
        Err(error) => {
            if let Err(cleanup) = staging.close() {
                return Err(format!(
                    "{error}; additionally failed to clean temporary restore data: {cleanup}"
                )
                .into());
            }
            Err(error)
        }
    }
}

fn validate_backup_tree(root: &Path) -> Result<()> {
    let mut directories = vec![root.to_path_buf()];
    let mut entries = 0u64;
    let mut size = 0u64;

    while let Some(directory) = directories.pop() {
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            let metadata = fs::symlink_metadata(entry.path())?;
            entries = entries
                .checked_add(1)
                .ok_or("prefix entry count overflow")?;
            if entries > MAX_BACKUP_ENTRIES {
                return Err("prefix contains too many entries to back up".into());
            }
            if metadata.file_type().is_dir() {
                directories.push(entry.path());
            } else if metadata.file_type().is_file() {
                size = size
                    .checked_add(metadata.len())
                    .ok_or("prefix size overflow")?;
                if size > MAX_BACKUP_UNPACKED_BYTES {
                    return Err("prefix exceeds the backup size limit".into());
                }
            } else if !metadata.file_type().is_symlink() {
                return Err(format!(
                    "prefix contains an unsupported file type: {}",
                    entry.path().display()
                )
                .into());
            }
        }
    }
    Ok(())
}

fn remove_prefix(
    context: &mut AppContext,
    name: &str,
    yes: bool,
    delete_files: bool,
) -> Result<Value> {
    remove_prefix_with_mount_check(context, name, yes, delete_files, paths::ensure_no_mounts)
}

fn remove_prefix_with_mount_check(
    context: &mut AppContext,
    name: &str,
    yes: bool,
    delete_files: bool,
    ensure_no_mounts: impl Fn(&std::path::Path) -> Result<()>,
) -> Result<Value> {
    let root = &context.root;
    if !yes {
        return Err(
            "removing a prefix requires --yes; managed prefix files and saves will be deleted"
                .into(),
        );
    }
    crate::app::name(name)?;
    let _target_lock = operations::lock_target(root, "prefix", name)?;
    if operations::has_apps(root, name)? {
        return Err("prefix has registered applications; unregister them first".into());
    }
    let prefix_dir = root.join("prefixes").join(name);
    if !fs::symlink_metadata(&prefix_dir)?.file_type().is_dir() {
        return Err("prefix is not a directory".into());
    }
    let prefix: Prefix = read_json(&prefix_dir.join("prefix.json"))?;
    let data = prefix
        .external
        .as_ref()
        .map(|external| external.data.clone())
        .unwrap_or_else(|| prefix_dir.join("data"));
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
            if paths::new_external_path(&external.data, root)? != external.data {
                return Err("invalid external prefix location".into());
            }
            verify_external(external)?;
            ensure_no_mounts(&external.data)?;
            check_prefix_stopped(&prefix)?;
            verify_external(external)?;
            ensure_no_mounts(&external.data)?;
            paths::remove_external_directory(&external.data, external.device, external.inode)?;
        }
        remove_managed(root, "prefixes", name, "prefix.json").map_err(|error| {
            format!(
                "{}; could not remove registration: {error}",
                if delete_files {
                    "external files deleted"
                } else {
                    "external files retained"
                }
            )
        })?;
        Ok(json!({ "removed": name, "files_deleted": delete_files }))
    } else {
        check_prefix_stopped(&prefix)?;
        remove_managed(root, "prefixes", name, "prefix.json")?;
        Ok(json!({ "removed": name }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{write_json, External};
    use std::os::unix::fs::MetadataExt;

    #[test]
    fn mounted_child_blocks_external_prefix_deletion_and_unregistration() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("managed");
        let prefix_dir = root.join("prefixes/game");
        let external = temp.path().join("external");
        let nested_mount = external.join("mounted");
        std::fs::create_dir_all(&prefix_dir).unwrap();
        std::fs::create_dir_all(root.join("locks")).unwrap();
        std::fs::create_dir_all(root.join("apps")).unwrap();
        std::fs::create_dir_all(&nested_mount).unwrap();
        std::fs::write(external.join("keep"), "prefix data").unwrap();
        std::fs::write(nested_mount.join("keep"), "mounted data").unwrap();

        let metadata = std::fs::symlink_metadata(&external).unwrap();
        let prefix = Prefix {
            name: "game".into(),
            base: "base".into(),
            kind: "wine".into(),
            path: external.clone(),
            runner: temp.path().join("wine"),
            steam_path: None,
            external: Some(External {
                data: external.clone(),
                device: metadata.dev(),
                inode: metadata.ino(),
            }),
        };
        write_json(&prefix_dir.join("prefix.json"), &prefix).unwrap();
        let mountinfo = format!(
            "31 20 0:44 / {} rw,relatime - tmpfs tmpfs rw\n",
            nested_mount.display()
        );
        let mut context = AppContext {
            root,
            config_path: None,
            lock: None,
        };

        let result = remove_prefix_with_mount_check(&mut context, "game", true, true, |path| {
            paths::ensure_no_mounts_with_info(path, mountinfo.as_bytes())
        });

        assert!(result
            .unwrap_err()
            .to_string()
            .contains("it contains a mount"));
        assert!(external.join("keep").is_file());
        assert!(nested_mount.join("keep").is_file());
        assert!(prefix_dir.join("prefix.json").is_file());
    }
}
