use crate::app::{
    check_prefix_stopped, config_file, create_base, list, read_json, remove_managed, AppContext,
    Base, Prefix, Result,
};
use crate::cli::BaseCommand;
use crate::{operations, source};
use serde_json::{json, Value};
use std::fs;

pub(super) fn run(context: &mut AppContext, command: BaseCommand) -> Result<Value> {
    let root = &context.root;
    match command {
        BaseCommand::Create { name, source: key } => {
            let config = config_file(context.config_path.clone())?;
            Ok(serde_json::to_value(create_base(
                root,
                &source::load(&config)?,
                &name,
                &key,
            )?)?)
        }
        BaseCommand::List => Ok(serde_json::to_value(list::<Base>(
            &root.join("bases"),
            "base.json",
        )?)?),
        BaseCommand::Install {
            name,
            components,
            steam_app_id,
            proton_version,
        } => {
            let target = operations::base(root, &name)?;
            let _target_lock = operations::lock_target(root, "base", &name)?;
            check_prefix_stopped(&target)?;
            drop(context.lock.take());
            operations::install_components(
                &target,
                &components,
                steam_app_id,
                proton_version.as_deref(),
            )
        }
        BaseCommand::Configure { name } => {
            let target = operations::base(root, &name)?;
            let _target_lock = operations::lock_target(root, "base", &name)?;
            check_prefix_stopped(&target)?;
            drop(context.lock.take());
            operations::configure(&target)?;
            Ok(json!({ "base": name, "completed": true }))
        }
        BaseCommand::Remove { name, yes } => {
            if !yes {
                return Err("removing a base requires --yes".into());
            }
            let prefixes = list::<Prefix>(&root.join("prefixes"), "prefix.json")?;
            if prefixes.iter().any(|prefix| prefix.base == name) {
                return Err("base is still referenced by a managed prefix".into());
            }
            crate::app::name(&name)?;
            let _target_lock = operations::lock_target(root, "base", &name)?;
            let base_dir = root.join("bases").join(&name);
            if !fs::symlink_metadata(&base_dir)?.file_type().is_dir() {
                return Err("base is not a directory".into());
            }
            let base: Base = read_json(&base_dir.join("base.json"))?;
            if base.name != name || !matches!(base.kind.as_str(), "wine" | "proton") {
                return Err("invalid base metadata".into());
            }
            let data = base_dir.join("data");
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
            remove_managed(root, "bases", &name, "base.json")?;
            Ok(json!({ "removed": name }))
        }
    }
}
