mod app;
mod catalog;
mod cli;
mod config;
mod operations;
mod paths;
mod source;
mod update;

pub(crate) use app::{
    check_prefix_stopped, cleanup_on_error, list, name, remove_managed, wineserver_path, Result,
};

fn main() {
    if let Err(error) = app::run() {
        eprintln!("prefixnest: {error}");
        std::process::exit(1);
    }
}
