# PrefixNest

[![CI](https://github.com/Penguin-DB/prefixnest/actions/workflows/ci.yml/badge.svg)](https://github.com/Penguin-DB/prefixnest/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)

[Česky](docs/README.cs.md)

PrefixNest is a Linux CLI that creates separate Wine and Proton environments
from reusable base prefixes. New prefixes are cloned with filesystem reflinks:
unchanged file data is shared between copies, while writes stay private to
each one. No background service or mount is needed.

> **Early version.** PrefixNest manages its own bases and prefixes; it does
> not modify existing launcher installations or automatically integrate with
> them.

> **A Wine prefix is not a security sandbox.** Wine, Proton and Windows
> programs can access files outside the prefix, including paths exposed by
> its symlinks.

## Why PrefixNest?

Every Wine or Proton environment combines a registry, DLLs, components,
game settings, and application files. Without a clean separation, one game,
test, or experiment can affect the others. Rebuilding a known-good
environment usually means copying directories manually, repeating
installations, and trying to track down changes.

PrefixNest solves this by using one verified base prefix as the starting point
for multiple independent prefixes:

- **Keep experiments isolated.** Registry, component, and configuration
  changes in one game or app stay separate from the other prefixes.
- **Create copies quickly and efficiently.** Reflinks share unchanged data,
  so prefixes do not need a complete copy of every file.
- **Start from clean, reproducible bases.** A new prefix begins from a known
  state and can be recreated if it becomes damaged.
- **Manage everything with one CLI.** Organize Wine and Proton runners,
  different bases, and multiple prefixes from a single interface.
- **Avoid background infrastructure.** PrefixNest needs no background service
  or additional mount or filesystem setup.

This is especially useful for players who run several games, users testing
configurations, or developers trying third-party tools or modules. PrefixNest
keeps these environments manageable and makes them easy to recreate. Wine and
Proton are still not security sandboxes.

## Contents

- [Why PrefixNest?](#why-prefixnest)
- [Requirements](#requirements)
- [Building and installing](#building-and-installing)
- [Quick start](#quick-start)
- [Configuration](#configuration)
- [Usage](#usage)
- [Launcher integration](docs/launcher-integration.md)
- [Changelog](CHANGELOG.md)
- [License](#license)
- [Tests](#tests)

## Requirements

- **Linux**, with Rust and Cargo to build and GNU `cp` at runtime.
- **A reflink-capable filesystem** (Btrfs is one example), with the base and
  prefix on the same filesystem and a mount configuration that supports
  reflinks. No ordinary-copy fallback is used.
- **A Wine or Proton runner** — a local installation or a trusted runner
  archive. Proton also needs a Steam installation path and its runtime
  dependencies.
- **Winetricks** for installing components; Proton also requires Protontricks
  and an installed Steam app that Protontricks can use to select a Steam
  runtime.
- **`/proc/self/mountinfo`** for safe removal; creating prefixes at external
  paths requires Linux `renameat2` with filesystem support for
  `RENAME_NOREPLACE`.

## Building and installing

Build with `cargo build --release`; the executable is
`target/release/prefixnest`.

Install the latest version from the public GitHub repository with:

```bash
cargo install --git https://github.com/Penguin-DB/prefixnest.git --locked
```

Version-tagged releases provide ready-to-use archives for
`x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-gnu` from the
[GitHub Releases page](https://github.com/Penguin-DB/prefixnest/releases).
Each includes the executable, shell completions, a man page, and license and
project documentation. The binaries require Linux with glibc and `liblzma`.
The same releases also include `.deb` packages for Debian/Ubuntu and `.rpm`
packages for Fedora and compatible distributions, for x86_64 and ARM64.
Packages install the CLI, man page, and Bash, Fish, and Zsh completions:

```bash
sudo apt install ./prefixnest_*_amd64.deb
# Or on Fedora:
sudo dnf install ./prefixnest-*-x86_64-unknown-linux-gnu.rpm
```

Use the system package manager to update package installations; `prefixnest
upgrade` only updates eligible user-local binary or Cargo installations.
Release assets include `SBOM-cargo.json`, a CycloneDX dependency inventory.
Download the archive for your architecture and `SHA256SUMS` from the same
release, then verify the downloaded archive, package, or SBOM with
`sha256sum --ignore-missing -c SHA256SUMS`. This detects
corruption; it is not a publisher signature. GitHub also stores a
Sigstore-signed build attestation for each archive, package, and the SBOM,
verifiable with the GitHub CLI:

```bash
gh attestation verify ./prefixnest-vX.Y.Z-aarch64-unknown-linux-gnu.tar.gz \
  --repo Penguin-DB/prefixnest
```

Replace `X.Y.Z` with the release version and verify the corresponding
downloaded asset. After verifying an archive, extract it and install its
`bin/prefixnest` in `~/.local/bin/prefixnest` to use binary self-upgrades.
Ensure `~/.local/bin` is on your `PATH`.

Release builds use the Rust toolchain pinned in `rust-toolchain.toml`. The
release workflow builds the executable twice from different source paths and
requires byte-for-byte identical binaries. To run that check locally:

```bash
bash scripts/verify-reproducible-build.sh x86_64-unknown-linux-gnu
```

With GNU Make:

| Target | Effect |
| --- | --- |
| `make` | Debug build |
| `make release` | Release build |
| `make install` | Install the CLI via Cargo (by default into `~/.cargo/bin`) |
| `make check` | Formatting checks, Clippy and tests |
| `make fmt-check`, `make lint`, `make test` | The individual checks from `make check` |
| `make fmt` | Format the code |
| `make clean` | Remove Cargo build artifacts |

Successful commands print JSON to stdout; progress and errors go to stderr.
Initialization output is kept in the base's log. Success exits with code 0;
errors are nonzero.

Generate shell completions or a man page to stdout:

```bash
prefixnest generate completions bash > prefixnest.bash
prefixnest generate man > prefixnest.1
```

Replace `bash` with `elvish`, `fish`, `powershell` or `zsh` for another shell.
`make docs` writes completions for all supported shells and the man page under
`target/`.

### Version checks and upgrades

```bash
prefixnest version
prefixnest version --check
prefixnest version --check --prerelease
prefixnest upgrade --method binary --yes
# Or, for a Cargo installation:
prefixnest upgrade --method cargo --yes
# Restore a specific older release:
prefixnest rollback --version 0.2.0 --method binary --yes
```

`version` reports the built-in version as JSON; `--check` queries GitHub's
latest stable release. Checks are explicit, not performed in the background.
Upgrade only installs a newer version and requires `--yes`. Neither command
initializes the data directory. Network, rate-limit and verification errors
are reported instead of being treated as an up-to-date result.
For authenticated GitHub API requests, PrefixNest uses `GH_TOKEN` or
`GITHUB_TOKEN` when set; the token is sent only to `api.github.com` over HTTPS.
Pass `--prerelease` to `version --check` or `upgrade` to include prereleases,
selected by semantic version. `rollback` explicitly selects an older release,
including a prerelease if named. It changes the executable only, not data,
configuration, shell completions or man pages; older versions may not be
compatible with data changed by a newer version. Back up your data first.

The binary method requires a glibc x86_64 or ARM64 build, `gh` with access to
GitHub attestations, and a running executable at `~/.local/bin/prefixnest`.
It verifies the release archive's GitHub SHA-256 and its signed provenance
for this repository, release workflow and tag before replacing the binary.
The Cargo method requires Cargo and a running executable at
`$CARGO_HOME/bin/prefixnest` (or `~/.cargo/bin/prefixnest`); it builds from
the release Git tag with `--locked`. The Cargo method trusts the repository
and tag and does **not** verify the binary attestation. Neither method upgrades
system/package-manager installations, shell completions, or man pages; use the
installation's package manager or update those files separately.

## Quick start

```bash
# Register a local Wine runner
prefixnest source add system-wine --kind wine --path /usr/bin/wine

# Initialize a reusable base, then clone a prefix for a game
prefixnest base create wine-base --source system-wine
prefixnest prefix create my-game --base wine-base

# Try it out
prefixnest prefix run my-game cmd.exe -- /c echo hello
```

The sections below cover configuration, Proton, downloaded runners,
Winetricks components, applications and removal in detail.

Run `prefixnest doctor` to check the selected data directory, mount
information, configured runner sources, every managed prefix's structure and
runner/wineserver availability, and optional component tools. It prints a
JSON report, does not run Wine or download remote sources, and exits nonzero
if a required check fails.

For examples of launching registered applications from Lutris or Heroic, see
the [launcher integration guide](docs/launcher-integration.md).

### Example for a first-time user: separate environments for two games

If Wine is already installed and your data directory is on a reflink-capable
filesystem, you can initialize one reusable base and create a separate
environment for each game:

```bash
# Point PrefixNest at the Wine executable already installed on your system
prefixnest source add system-wine --kind wine --path /usr/bin/wine

# Set up one clean base (the first initialization can take a few minutes)
prefixnest base create gaming-base --source system-wine

# Give each game its own independent prefix
prefixnest prefix create game-a --base gaming-base
prefixnest prefix create game-b --base gaming-base

# Install a Windows game into game-a, then inspect the discovered executables
prefixnest app install game-a /absolute/path/to/game-setup.exe
prefixnest app discover game-a

# Register the game's executable using a path shown by app discover
prefixnest app add game-a-app --prefix game-a \
  --exe 'Program Files/Example Game/game.exe'
prefixnest app run game-a-app
```

The base is a reusable starting point; each game prefix gets its own changes,
settings, and any saves stored inside that prefix. Reflinks let the new
prefixes initially share unchanged file data with the base instead of making
a full independent copy, while later writes remain separate. This can save
disk space and makes it easier to keep game-specific dependencies or
experiments apart. Creating or changing the base later does not update
prefixes that already exist. These separate prefixes are for organization
and compatibility, not security isolation: Wine programs can still access
files outside them.

## Configuration

PrefixNest reads `~/.config/prefixnest/config.json` (or
`$XDG_CONFIG_HOME/prefixnest/config.json`):

```json
{
  "initialization_timeout_seconds": 300,
  "sources": {
    "system-wine": {
      "kind": "wine",
      "path": "/usr/bin/wine"
    },
    "my-proton": {
      "kind": "proton",
      "path": "/absolute/path/to/GE-Proton/proton",
      "steam_path": "/absolute/path/to/Steam"
    },
    "downloaded-wine": {
      "kind": "wine",
      "url": "https://example.org/wine.tar.gz",
      "sha256": "REPLACE_WITH_64_HEX_DIGITS_FROM_A_TRUSTED_SOURCE",
      "subpath": "wine/bin/wine"
    },
    "prepared-wine-base": {
      "kind": "wine-base",
      "url": "https://example.org/wine-prefix.tar.gz",
      "sha256": "REPLACE_WITH_64_HEX_DIGITS_FROM_A_TRUSTED_SOURCE",
      "subpath": "prefix",
      "runner": "system-wine"
    }
  }
}
```

Replace the example paths, URLs and hashes. Each source takes exactly one
absolute `path` or HTTPS `url`.

### Source kinds

| `kind` | Meaning |
| --- | --- |
| `wine` | Wine runner executable used to initialize new bases |
| `proton` | Proton runner; also requires `steam_path` |
| `wine-base`, `proton-base` | Prepared base directory to import; `runner` must name a configured source of the corresponding type |

### Downloaded sources

- URL sources require a SHA-256 digest and a tar archive compressed with
  gzip, xz or zstd; `subpath` selects a file or directory within it.
  Compression is detected from the archive contents.
- Downloads are limited to 8 GiB and extracted entries to 16 GiB and one
  million entries. Special files and unsupported global PAX metadata are
  rejected.
- Checksums verify the downloaded bytes, not the publisher's identity: obtain
  the digest separately from a trusted source.
- Downloaded archives are cached by digest under the data directory and
  reused without rechecking extracted files; protect this directory from
  unwanted modifications.
- Sources and runners can contain executable code: only use those you trust.

### Base initialization

Initialization and the subsequent wineserver wait each have the configured
timeout (`initialization_timeout_seconds`, 300 seconds by default). Runner
output is written to `runner.log` in the base directory.

If initialization fails or times out, the incomplete base is retained because
Wine processes may still be running. Stop those processes and inspect the
directory before removing it manually.

### Imported bases

`wine` and `proton` sources select the runner executable used to initialize a
new base. `wine-base` and `proton-base` instead import a prepared directory:

- A Wine base is the prefix directory itself; a Proton base is the entire
  compatibility-data directory containing `pfx` and Proton's metadata.
- Close all programs using an imported prefix before copying it.
- PrefixNest checks basic structure, but cannot verify that an imported base
  matches the declared runner or is free of game-specific data.
- Importing a base uses a normal copy and may require its full size in free
  space; reflinks are required when creating game prefixes.

### Pinning runner versions

Pin runner versions and retain their files: metadata records their paths, not
a verified version of every runner file. Updating or deleting a runner in
place can affect existing prefixes. Changing a source configuration does not
update existing bases or prefixes. Base metadata records the source names and
configured archive digests, but not a hash of a local runner.

### Managing sources from the CLI

```bash
prefixnest source add system-wine --kind wine --path /usr/bin/wine
prefixnest source list
prefixnest source remove system-wine
```

- `source add` also accepts `--url`, `--sha256`, `--subpath`, `--runner` and
  `--steam-path` as appropriate for the source kind. It does not download the
  source.
- Removal changes only configuration, not existing bases, prefixes, runner
  files or the download cache; it refuses to remove a runner referenced by a
  configured base source.
- Config updates are locked and atomic. A symlink configuration file or
  unknown configuration fields are rejected when editing.

### Browsing the release catalog

```bash
prefixnest catalog list ge-proton
prefixnest catalog list wine-kron4ek --page 2
prefixnest catalog add my-proton --family ge-proton --tag GE-Proton10-1 \
  --asset GE-Proton10-1.tar.gz --subpath GE-Proton10-1/proton \
  --steam-path /absolute/path/to/Steam
```

The catalog lists GitHub Releases for GE-Proton and Kron4ek Wine in pages of
30. Choose an exact tag and archive asset from its output, and supply the
runner's relative path inside that archive as `--subpath`. The example above
is illustrative; check the current listing and archive layout.

`catalog add` registers the asset's GitHub-provided SHA-256 and refuses assets
without one. This digest is not an independent publisher signature; verify it
separately if publisher authenticity matters. Download and extraction happen
on base creation.

## Usage

### Creating bases and prefixes

```bash
prefixnest base create wine-base --source system-wine
prefixnest prefix create my-game --base wine-base
prefixnest base list
prefixnest prefix list
```

By default the data directory is `~/.local/share/prefixnest`, or
`$XDG_DATA_HOME/prefixnest`. Use `--config /absolute/config.json` and
`--data-dir /absolute/data` to choose other locations. Choose the data
directory on the filesystem where the prefixes should live — PrefixNest does
not move an existing prefix.

To create a prefix elsewhere on the same reflink-capable filesystem:

```bash
prefixnest prefix create my-game --base wine-base --path /absolute/path/to/my-game
```

- The parent must already exist and the target must not exist, including as a
  symlink.
- The path names the Wine prefix directory or the **whole** Proton
  compatibility-data directory, not its `pfx` subdirectory.
- PrefixNest clones into a temporary sibling and publishes it without
  replacing an existing target. A failed operation after publication retains
  the directory and reports its location for manual inspection.

### Launching with the recorded runner

`prefix create` returns JSON containing `path`, `kind`, `runner`, `base` and
`steam_path`:

- **Wine:** set `WINEPREFIX` to `path` when launching with the recorded
  runner.
- **Proton:** `path` is `pfx`; set `STEAM_COMPAT_DATA_PATH` to its parent
  directory and `STEAM_COMPAT_CLIENT_INSTALL_PATH` to `steam_path`, then use
  the recorded Proton runner.

Actual launcher/runtime integration may require additional environment
settings.

### Components and configuration

Install Winetricks components or settings into a base before creating game
prefixes, or into an individual prefix:

```bash
prefixnest base install wine-base corefonts
prefixnest base configure wine-base
prefixnest prefix create my-game --base wine-base
prefixnest prefix install my-game vcrun2022
prefixnest prefix configure my-game
```

`configure` opens `winecfg`; component names and settings are Winetricks
verbs. Pass Winetricks options after `--`, for example
`prefixnest prefix install my-game -- -q win10`.

Keep in mind:

- Winetricks can download and execute third-party installers and may require
  interaction or license acceptance. The user must trust those installers.
- A failed operation may leave changes in the target; there is no rollback.
- Changes to a base affect only prefixes created afterward, not existing
  copies.
- Close its programs before modifying a base or installing components in a
  prefix. Component installation waits for Wine processes to exit; a
  persistent process can keep it waiting.

For Proton, provide an installed Steam app ID and the exact Proton tool name
known to Steam:

```bash
protontricks -l
prefixnest prefix install my-proton-game --steam-app-id 12345 \
  --proton-version GE-Proton11-17-x86_64 -- -q win10
```

The same options work with `base install`. The Steam app selects the runtime;
PrefixNest supplies its own compatibility-data path. Protontricks and
Winetricks must be available on `PATH`, and Steam must recognize both the app
and that Proton version. Before Winetricks runs, PrefixNest verifies that
Protontricks selected the recorded runner and the intended prefix; a mismatch
is an error. Flatpak installations may need a host-accessible wrapper and
filesystem permissions. Not every Proton version, runtime or Winetricks verb
is compatible.

### Installing and running applications

To open an EXE or MSI directly in a managed prefix:

```bash
prefixnest desktop open --prefix my-game /absolute/path/to/setup.exe
prefixnest desktop open --prefix my-game /absolute/path/to/setup.msi
```

For file-manager **Open With** and double-click integration, first install
the optional desktop entry:

```bash
# Ask which prefix to use each time:
prefixnest desktop install
# Or use one prefix automatically; --replace updates an existing entry:
prefixnest desktop install --prefix my-game --replace
```

Choose “PrefixNest Windows program” in your file manager's **Open With**
menu; use its settings to make that choice the default if desired.
Installation does not change default associations. `zenity` is required for
the prefix chooser, `update-desktop-database` (desktop-file-utils) for
installation, and a terminal emulator for the desktop entry. The entry records
the current executable and data directory: reinstall it with `--replace` if
they change. EXE files run directly; MSI files run via `msiexec /i` and require
the prefix's `Z:` drive to point to `/`. Files are run, not sandboxed: open
only programs you trust.

```bash
prefixnest app install my-game /absolute/path/to/setup.exe -- /silent
prefixnest app discover my-game
prefixnest app add my-game --prefix my-game --exe 'Program Files/My Game/game.exe'
prefixnest app list
prefixnest app run my-game -- --example-argument
prefixnest app remove my-game

prefixnest prefix run my-game cmd.exe -- /c echo hello
```

`app install` runs the installer, waits for its Wine processes to exit, and
returns executable candidates as JSON. `app discover` lists them again.
Candidates are `.exe` files under `drive_c`, relative to that directory; the
Windows system directory and symlinks are not searched. This is a list of
candidates, not automatic detection of the correct game: select one with
`app add`.

Applications installed outside `drive_c` are not discoverable or registrable,
but can be launched with `prefix run`. MSI installers can be started with
`prefix run my-game msiexec.exe -- /i 'Z:\path\to\setup.msi'` using their
Windows path.

- Arguments after `--` are passed to the program without shell
  interpretation.
- Launch arguments are supplied on each run; they are not saved in
  application metadata.
- Commands wait for the launched process and send its stdout to stderr,
  preserving JSON on stdout.
- `app remove` unregisters an application without deleting files. Unregister
  applications before removing their prefix.
- PrefixNest allows concurrent launches in a prefix, but prevents its own
  conflicting operations and removal while a launch or installation is
  running.

### Backing up and restoring prefixes

Back up a managed prefix while its programs are closed, then restore it under
a new name:

```bash
prefixnest prefix backup my-game --output ./my-game.tar.zst
prefixnest prefix restore ./my-game.tar.zst --name my-game-restored
```

Backups include the prefix data and its Wine/Proton runner metadata; they
preserve Wine symlinks. Prefixes registered at external paths are deliberately
excluded, and backup refuses to traverse mounted directories. Archives are
limited to 128 GiB of uncompressed data and one million entries. Restore never
replaces an existing prefix. The archive does not contain Wine, Proton, Steam,
or the reusable base; stored runner and Steam paths are absolute paths from
the original installation and must be available on the restoring system.

### Removing prefixes and bases

Close all programs using the environment before deleting it:

```bash
prefixnest prefix remove my-game --yes
prefixnest base remove wine-base --yes
```

Removing a prefix stored in the managed data directory deletes everything
inside it, including games and saves. For a prefix created with `--path`,
ordinary removal only unregisters it and leaves its files untouched. To
delete those files as well, use
`prefixnest prefix remove my-game --delete-files --yes`. File deletion checks
the original external directory's identity, refuses mounts at or below it,
checks the associated wineserver, and removes entries relative to open
directory handles without following symlinks. A base cannot be removed while
referenced by a managed prefix.

### Concurrency and safety notes

- The removal checks cannot prevent another process from starting Wine,
  replacing paths, or changing mounts concurrently; keep the environment
  closed and do not modify its directories or mounts during PrefixNest
  operations.
- The runner must remain available for wineserver checks. Unregistering an
  external prefix without deleting files does not perform those checks.
- The base must remain unchanged while copies are being created. PrefixNest
  coordinates its own operations, but cannot prevent other programs from
  changing the base.
- If initialization or copying is interrupted, an incomplete directory may
  need manual inspection and cleanup before reusing its name.

## Tests

Unit tests are in `tests/unit/`; CLI and runtime integration tests are in
`tests/`. Run `cargo test`.

- CI validates desktop entry and Open With registration on Ubuntu 22.04 and
  24.04, then launches the generated entry under Xvfb and interacts with the
  GTK/GIO and KDE KIO handlers. Both open the prefix chooser and run a fixture
  EXE. This tests desktop activation, not a complete GNOME Shell or Plasma
  session.
  To run the checks locally, install `desktop-file-utils`, `shared-mime-info`,
  `libgtk-3-bin`, `kio`, `kde-cli-tools`, `libkf5service-bin`, `dbus-x11`,
  `xvfb`, `xdotool`, `zenity`, and GLib's `gio`:

  ```bash
  cargo build --locked
  bash scripts/desktop-integration-test.sh "$PWD/target/debug/prefixnest"
  xvfb-run -a dbus-run-session -- \
    bash scripts/desktop-gui-test.sh "$PWD/target/debug/prefixnest"
  ```

- After publishing a stable release, the release workflow installs the
  previous supported release in isolated directories and exercises binary
  and Cargo upgrade/rollback paths.
- Tests requiring actual reflinks skip that part when the temporary
  filesystem lacks support; set `TMPDIR` to a directory on Btrfs to exercise
  it. The ignored `reflink_shares_physical_extents` test additionally
  requires `filefrag`.
- Ignored runtime tests require `PREFIXNEST_TEST_WINE`, or
  `PREFIXNEST_TEST_PROTON` and `PREFIXNEST_TEST_STEAM`; they use isolated
  temporary homes and data directories. The Proton test makes a reflinked
  runner copy so that Proton's startup maintenance does not modify the
  installed build.
- To additionally exercise Protontricks, set `PREFIXNEST_TEST_STEAM_APP_ID`
  to an installed Steam app ID and `PREFIXNEST_TEST_PROTON_VERSION` to the
  exact Steam tool name. The test uses the installed runner through
  Protontricks with an isolated compatibility-data directory.
- Set `PREFIXNEST_TEST_WINETRICKS` to also exercise Winetricks in the real
  Wine test.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or the
[MIT license](LICENSE-MIT), at your option.
