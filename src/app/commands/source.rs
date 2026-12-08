use crate::app::{config_file, AppContext, Result};
use crate::cli::SourceCommand;
use crate::{config, source};
use serde_json::{json, Value};

pub(super) fn run(context: &AppContext, command: SourceCommand) -> Result<Value> {
    let path = config_file(context.config_path.clone())?;
    match command {
        SourceCommand::List => Ok(serde_json::to_value(source::load(&path)?.sources)?),
        SourceCommand::Add(args) => {
            let name = args.name;
            config::add(
                &path,
                &name,
                source::Source {
                    kind: args.kind,
                    path: args.path,
                    url: args.url,
                    sha256: args.sha256,
                    subpath: args.subpath.unwrap_or_default(),
                    runner: args.runner,
                    steam_path: args.steam_path,
                },
            )?;
            Ok(json!({ "added": name }))
        }
        SourceCommand::Remove { name } => {
            config::remove(&path, &name)?;
            Ok(json!({ "removed": name }))
        }
    }
}
