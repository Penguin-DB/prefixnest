mod base;
mod catalog;
mod desktop;
mod doctor;
mod prefix;
mod quickstart;
mod source;

use crate::app::{AppContext, Result};
use crate::cli::Commands;
use serde_json::Value;

pub(super) fn dispatch(context: &mut AppContext, command: Commands) -> Result<Value> {
    match command {
        Commands::Catalog { command } => catalog::run(context, command),
        Commands::Source { command } => source::run(context, command),
        Commands::Base { command } => base::run(context, command),
        Commands::Prefix { command } => prefix::run(context, command),
        Commands::App { command } => {
            crate::operations::app_command(&context.root, command, &mut context.lock)
        }
        Commands::Quickstart {
            name,
            source,
            base,
            installer,
            exe,
            run,
            prefix_only,
        } => quickstart::run(
            context,
            &name,
            quickstart::QuickstartArgs {
                source: source.as_deref(),
                base: base.as_deref(),
                installer: installer.as_deref(),
                exe: exe.as_deref(),
                run,
                prefix_only,
            },
        ),
        Commands::Doctor => doctor::run(context),
        Commands::Desktop { command } => desktop::run(context, command),
        Commands::Generate { .. }
        | Commands::Version { .. }
        | Commands::Upgrade { .. }
        | Commands::Rollback { .. } => {
            Err("generation command was not handled before initialization".into())
        }
    }
}
