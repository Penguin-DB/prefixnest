use crate::{catalog, operations, source::SourceKind};
use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(version, about = "Manage space-efficient Wine and Proton prefixes")]
pub(crate) struct Cli {
    /// JSON configuration file.
    #[arg(long, global = true)]
    pub(crate) config: Option<PathBuf>,
    /// Managed data directory, on a reflink-capable filesystem.
    #[arg(long, global = true)]
    pub(crate) data_dir: Option<PathBuf>,
    #[command(subcommand)]
    pub(crate) command: Commands,
}

#[derive(Subcommand)]
pub(crate) enum Commands {
    /// Browse published runner releases and register pinned assets.
    Catalog {
        #[command(subcommand)]
        command: CatalogCommand,
    },
    /// Manage configured sources without downloading them.
    Source {
        #[command(subcommand)]
        command: SourceCommand,
    },
    Base {
        #[command(subcommand)]
        command: BaseCommand,
    },
    Prefix {
        #[command(subcommand)]
        command: PrefixCommand,
    },
    /// Install, register and launch applications.
    App {
        #[command(subcommand)]
        command: operations::AppCommand,
    },
    /// Create a base and prefix, optionally install and register an application.
    Quickstart {
        name: String,
        /// Create or reuse the `<name>-base` base from this source.
        #[arg(long, conflicts_with = "base")]
        source: Option<String>,
        /// Use an existing reusable base.
        #[arg(long, conflicts_with = "source")]
        base: Option<String>,
        /// Windows installer or setup executable to run inside the prefix.
        #[arg(long)]
        installer: Option<PathBuf>,
        /// Executable to register, relative to the prefix's drive_c.
        #[arg(long)]
        exe: Option<PathBuf>,
        /// Launch the registered executable after setup.
        #[arg(long, requires = "exe")]
        run: bool,
        /// Create only the prefix and do not install or register an application.
        #[arg(long, conflicts_with_all = ["installer", "exe", "run"])]
        prefix_only: bool,
    },
    /// Check host prerequisites and configured runner sources.
    Doctor,
    /// Show the installed version, optionally checking GitHub for updates.
    Version {
        /// Query the latest stable GitHub release.
        #[arg(long)]
        check: bool,
        /// Include prereleases when checking for updates.
        #[arg(long, requires = "check")]
        prerelease: bool,
    },
    /// Upgrade an existing installation to the latest stable release.
    Upgrade {
        /// Installation method to use.
        #[arg(long, value_enum)]
        method: crate::update::Method,
        /// Confirm replacement of the installed executable.
        #[arg(long)]
        yes: bool,
        /// Include prereleases when selecting a newer version.
        #[arg(long)]
        prerelease: bool,
    },
    /// Install a specific older release.
    Rollback {
        /// Version to install, for example 0.2.0.
        #[arg(long)]
        version: String,
        #[arg(long, value_enum)]
        method: crate::update::Method,
        #[arg(long)]
        yes: bool,
    },
    /// Install or use the optional desktop file association.
    Desktop {
        #[command(subcommand)]
        command: DesktopCommand,
    },
    /// Generate shell completions or a man page.
    Generate {
        #[command(subcommand)]
        command: GenerateCommand,
    },
}

#[derive(Subcommand)]
pub(crate) enum DesktopCommand {
    /// Install an Open With entry without changing default associations.
    Install {
        /// Use this prefix instead of prompting when opening a file.
        #[arg(long)]
        prefix: Option<String>,
        /// Replace an existing PrefixNest desktop entry.
        #[arg(long)]
        replace: bool,
    },
    /// Open an EXE or MSI in a prefix.
    Open {
        /// Use this prefix instead of prompting.
        #[arg(long)]
        prefix: Option<String>,
        file: PathBuf,
    },
}

#[derive(Subcommand)]
pub(crate) enum GenerateCommand {
    /// Print shell completions to stdout.
    Completions {
        #[arg(value_enum)]
        shell: clap_complete::Shell,
    },
    /// Print the man page to stdout.
    Man,
}

#[derive(Subcommand)]
pub(crate) enum CatalogCommand {
    /// List one page of releases.
    List {
        #[arg(value_enum)]
        family: catalog::Family,
        #[arg(long, default_value_t = 1)]
        page: u32,
    },
    /// Add a specific release asset to the source configuration.
    Add {
        name: String,
        #[arg(long, value_enum)]
        family: catalog::Family,
        #[arg(long)]
        tag: String,
        #[arg(long)]
        asset: String,
        #[arg(long)]
        subpath: PathBuf,
        #[arg(long)]
        steam_path: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
pub(crate) enum SourceCommand {
    /// List configured sources.
    List,
    /// Add a source without replacing an existing entry.
    Add(SourceArgs),
    /// Remove a source from the configuration (not downloaded files).
    Remove { name: String },
}

#[derive(Args)]
pub(crate) struct SourceArgs {
    pub(crate) name: String,
    #[arg(long, value_enum)]
    pub(crate) kind: SourceKind,
    #[arg(long, conflicts_with = "url")]
    pub(crate) path: Option<PathBuf>,
    #[arg(long, conflicts_with = "path")]
    pub(crate) url: Option<String>,
    #[arg(long)]
    pub(crate) sha256: Option<String>,
    #[arg(long)]
    pub(crate) subpath: Option<PathBuf>,
    #[arg(long)]
    pub(crate) runner: Option<String>,
    #[arg(long)]
    pub(crate) steam_path: Option<PathBuf>,
}

#[derive(Subcommand)]
pub(crate) enum BaseCommand {
    /// Initialize or import a base from a configured source.
    Create {
        name: String,
        #[arg(long)]
        source: String,
    },
    /// List managed bases.
    List,
    /// Install Winetricks components into a reusable base.
    Install {
        name: String,
        /// Steam app ID used by Protontricks to select a Steam runtime.
        #[arg(long)]
        steam_app_id: Option<u32>,
        /// Exact Proton tool name known to Steam.
        #[arg(long)]
        proton_version: Option<String>,
        #[arg(required = true, num_args = 1..)]
        components: Vec<String>,
    },
    /// Open Wine configuration for a reusable base.
    Configure { name: String },
    /// Remove an unused base.
    Remove {
        name: String,
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand)]
pub(crate) enum PrefixCommand {
    /// Create an isolated reflink clone of a base.
    Create {
        name: String,
        #[arg(long)]
        base: String,
        /// New directory for Wine prefix or Proton compatibility data.
        #[arg(long)]
        path: Option<PathBuf>,
    },
    /// List managed prefixes.
    List,
    /// Run a Windows program or command in a prefix.
    Run {
        name: String,
        program: std::ffi::OsString,
        #[arg(last = true)]
        args: Vec<std::ffi::OsString>,
    },
    /// Open Wine configuration for a prefix.
    Configure { name: String },
    /// Install Winetricks components into a prefix.
    Install {
        name: String,
        #[arg(long)]
        steam_app_id: Option<u32>,
        #[arg(long)]
        proton_version: Option<String>,
        #[arg(required = true, num_args = 1..)]
        components: Vec<String>,
    },
    /// Remove a prefix; external files are kept unless --delete-files is given.
    Remove {
        name: String,
        #[arg(long)]
        yes: bool,
        /// Also delete an external prefix's files.
        #[arg(long)]
        delete_files: bool,
    },
    /// Create a compressed backup of a managed prefix.
    Backup {
        name: String,
        /// New archive path; existing files are never overwritten.
        #[arg(long)]
        output: PathBuf,
    },
    /// Restore a backup as a new prefix; existing prefixes are never overwritten.
    Restore {
        archive: PathBuf,
        /// New name for the restored prefix.
        #[arg(long)]
        name: String,
    },
}
