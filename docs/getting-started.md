# Getting started

[Česky](getting-started.cs.md) · [README](../README.md)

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

### Simplified setup

Use `quickstart` to create a reusable base, an isolated prefix, and optionally
install and register an application in one command:

```bash
prefixnest quickstart wow \
  --source system-wine \
  --installer /absolute/path/to/Installer.exe \
  --exe 'World of Warcraft/_retail_/Wow.exe' \
  --run
```

The source is used for a base named `<app>-base`; the prefix and registered
application use the app name. If the base already exists and belongs to the
same source, `quickstart` reuses it. Use an existing base instead:

```bash
prefixnest quickstart wow \
  --base gaming-base \
  --installer /absolute/path/to/Installer.exe \
  --exe 'World of Warcraft/_retail_/Wow.exe'
```

For GE-Proton, provide the Proton source:

```bash
prefixnest quickstart wow \
  --source ge-proton \
  --installer /absolute/path/to/Installer.exe \
  --exe 'World of Warcraft/_retail_/Wow.exe' \
  --run
```

The command prints JSON with the prefix, base, executable candidates and
registered app. Omit `--installer` and `--exe` to create only the prefix:

```bash
prefixnest quickstart wow --source system-wine --prefix-only
```

For examples of launching registered applications from Lutris or Heroic, see
the [launcher integration guide](launcher-integration.md).

### Installing games and launchers

PrefixNest can manage a Windows game installer, but it does not replace Steam
or Lutris. Choose the workflow based on how the game is distributed:

**A non-Steam Windows game**

Create a Wine or Proton prefix, run the installer inside it, discover the
installed executable, register it, and launch it:

```bash
prefixnest prefix create my-game --base wine-base
prefixnest app install my-game /absolute/path/to/game-setup.exe
prefixnest app discover my-game
prefixnest app add my-game-app --prefix my-game \
  --exe 'Program Files/Example Game/game.exe'
prefixnest app run my-game-app
```

The executable path must be one of the paths reported by `app discover`.
Pass silent installer options after `--`, for example
`prefixnest app install my-game setup.exe -- /silent`.

#### Example: World of Warcraft outside Steam

This example installs and launches WoW without adding it to Steam or Lutris:

```bash
# Prepare a separate Wine environment
prefixnest source add system-wine --kind wine --path /usr/bin/wine
prefixnest base create wow-wine-base --source system-wine
prefixnest prefix create wow-wine --base wow-wine-base

# Run the downloaded WoW or Battle.net installer
prefixnest app install wow-wine /absolute/path/to/Installer.exe
prefixnest app discover wow-wine

# Register the launcher or game executable reported by app discover
prefixnest app add wow-wine-app --prefix wow-wine \
  --exe 'World of Warcraft/_retail_/Wow.exe'
prefixnest app run wow-wine-app
```

Use the exact relative path printed by `app discover`; the executable can be
outside `drive_c` or named differently by the publisher. The same prefix can
register Battle.net Launcher or add-on managers separately. PrefixNest does
not install or update WoW and does not add it to any launcher.

To run the same kind of standalone setup with GE-Proton, register the runner
and Steam installation first. The GE-Proton executable is not run through
Steam; Steam is still recorded because Proton requires its installation path:

```bash
prefixnest source add ge-proton --kind proton \
  --path /absolute/path/to/GE-Proton/proton \
  --steam-path /absolute/path/to/Steam
prefixnest base create wow-proton-base --source ge-proton
prefixnest prefix create wow-ge-proton --base wow-proton-base

prefixnest app install wow-ge-proton /absolute/path/to/Installer.exe
prefixnest app discover wow-ge-proton
prefixnest app add wow-ge-proton-app --prefix wow-ge-proton \
  --exe 'World of Warcraft/_retail_/Wow.exe'
prefixnest app run wow-ge-proton-app
```

For Lutris or another launcher, run `app run wow-ge-proton-app` as a native
Linux command and do not add a second Proton runner. Lutris does not need to
add WoW to Steam for this setup. GE-Proton compatibility may vary by WoW
version and launcher, so verify the executable and settings against
`app discover`.

**An existing Steam Windows game**

PrefixNest does not modify an existing Steam library or Steam-managed Proton
prefix. Keep using Steam for games and prefixes that Steam already manages.
For a separate PrefixNest-managed copy, register Proton and create a prefix,
install the game in that prefix, and register the executable. For Proton
components, Steam app IDs and Protontricks are described in
[Components and configuration](#components-and-configuration).

Steam is not required for every setup, but Proton prefixes do record the
Steam installation path and require the corresponding Steam runtime.

**Steam or another Windows launcher**

A Windows Steam client can be installed in a Wine base like another Windows
application:

```bash
prefixnest prefix create steam-wine --base wine-base
prefixnest app install steam-wine /absolute/path/to/SteamSetup.exe
prefixnest app discover steam-wine
prefixnest app add steam-windows --prefix steam-wine \
  --exe 'Program Files/Steam/Steam.exe'
prefixnest app run steam-windows
```

This is a separate Windows Steam installation managed by PrefixNest. It does
not create or replace a Proton prefix used by your Linux Steam installation.
Native Linux Steam and native Linux Lutris games should generally be launched
normally and do not need a Wine prefix.

**Lutris**

In Lutris, add the game using the **Linux** runner. Set the executable to
`prefixnest` and the arguments to:

```text
app run my-game-app
```

Use `--data-dir /absolute/path/to/data app run my-game-app` if you created
the prefix with a custom `--data-dir`. Do not configure a second Wine or
Proton runner for this Lutris entry; PrefixNest starts the runner recorded
with the prefix. Lutris can also launch a Windows Steam installer or other
Windows application through the same PrefixNest command.

Lutris, Heroic, and Steam can coexist with PrefixNest, but each existing
launcher installation is left unchanged. PrefixNest's role is to manage the
prefix and launch the registered application inside it.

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
