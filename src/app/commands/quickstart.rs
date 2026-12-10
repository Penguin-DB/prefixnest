use crate::app::{config_file, create_base, create_prefix, read_json, AppContext, Base, Result};
use crate::{operations, source};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

pub(super) struct QuickstartArgs<'a> {
    pub(super) source: Option<&'a str>,
    pub(super) base: Option<&'a str>,
    pub(super) installer: Option<&'a Path>,
    pub(super) exe: Option<&'a Path>,
    pub(super) run: bool,
    pub(super) prefix_only: bool,
}

pub(super) fn run(context: &mut AppContext, name: &str, args: QuickstartArgs<'_>) -> Result<Value> {
    crate::app::name(name)?;
    if args.source.is_none() && args.base.is_none() {
        return Err("quickstart requires --source or --base".into());
    }
    if args.prefix_only && (args.installer.is_some() || args.exe.is_some() || args.run) {
        return Err(
            "--prefix-only cannot be combined with installer or application options".into(),
        );
    }

    let root = &context.root;
    let selected_base = if let Some(base_name) = args.base {
        crate::app::name(base_name)?;
        operations::base(root, base_name)?;
        base_name.to_owned()
    } else {
        let source_name = args.source.ok_or("--source is required")?;
        crate::app::name(source_name)?;
        let base_name = format!("{name}-base");

        let base_dir = root.join("bases").join(&base_name);
        if fs::symlink_metadata(&base_dir).is_ok() {
            let base: Base = read_json(&base_dir.join("base.json"))?;
            if base.name != base_name {
                return Err("base metadata does not match its name".into());
            }
            if base.source != source_name {
                return Err(format!(
                    "base {base_name} belongs to source {}; use --base or choose another app name",
                    base.source
                )
                .into());
            }
        } else {
            let config = config_file(context.config_path.clone())?;
            create_base(root, &source::load(&config)?, &base_name, source_name)?;
        }
        base_name
    };

    let prefix = create_prefix(root, name, &selected_base, None)?;

    if args.prefix_only {
        return Ok(json!({
            "prefix": name,
            "base": selected_base,
            "kind": prefix.kind,
            "path": prefix.path
        }));
    }

    let mut candidates = Vec::new();
    if let Some(installer) = args.installer {
        let value = operations::app_command(
            root,
            crate::operations::AppCommand::Install {
                prefix: name.to_owned(),
                installer: installer.to_owned(),
                args: Vec::new(),
            },
            &mut context.lock,
        )?;
        candidates = value
            .get("candidates")
            .and_then(|value| value.as_array())
            .cloned()
            .unwrap_or_default();
    }

    let mut app = None;
    if let Some(exe) = args.exe {
        app = Some(operations::app_command(
            root,
            crate::operations::AppCommand::Add {
                name: name.to_owned(),
                prefix: name.to_owned(),
                exe: exe.to_owned(),
            },
            &mut context.lock,
        )?);
    }

    if args.run {
        operations::app_command(
            root,
            crate::operations::AppCommand::Run {
                name: name.to_owned(),
                args: Vec::new(),
            },
            &mut context.lock,
        )?;
    }

    Ok(json!({
        "prefix": name,
        "base": selected_base,
        "kind": prefix.kind,
        "path": prefix.path,
        "candidates": candidates,
        "app": app,
        "run": args.run
    }))
}
