use crate::app::{
    check_prefix_stopped, create_prefix, list, read_json, remove_managed, verify_external,
    AppContext, Prefix, Result,
};
use crate::cli::PrefixCommand;
use crate::{operations, paths};
use serde_json::{json, Value};
use std::fs;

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
    }
}

fn remove_prefix(
    context: &mut AppContext,
    name: &str,
    yes: bool,
    delete_files: bool,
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
            paths::ensure_no_mounts(&external.data)?;
            check_prefix_stopped(&prefix)?;
            verify_external(external)?;
            paths::ensure_no_mounts(&external.data)?;
            fs::remove_dir_all(&external.data)?;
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
