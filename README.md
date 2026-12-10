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
- [Installation](docs/installation.md)
- [Getting started](docs/getting-started.md)
- [Quickstart WOW example](docs/getting-started.md#simplified-setup)
- [Configuration and usage](docs/usage.md)
- [Launcher integration](docs/launcher-integration.md)
- [World of Warcraft outside Steam](docs/getting-started.md#example-world-of-warcraft-outside-steam)
- [Changelog](CHANGELOG.md)
- [License](#license)
- [Tests](#tests)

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
