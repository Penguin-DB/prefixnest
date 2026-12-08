use crate::app::{config_file, AppContext, Result};
use crate::cli::CatalogCommand;
use crate::{catalog, config};
use serde_json::{json, Value};

pub(super) fn run(context: &AppContext, command: CatalogCommand) -> Result<Value> {
    match command {
        CatalogCommand::List { family, page } => {
            Ok(serde_json::to_value(catalog::list(family, page)?)?)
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
            config::add(&config_file(context.config_path.clone())?, &name, source)?;
            Ok(json!({ "added": name, "tag": tag, "asset": asset }))
        }
    }
}
