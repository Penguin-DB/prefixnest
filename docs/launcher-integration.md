# Launcher integration

[Česky](launcher-integration.cs.md) · [README](../README.md)

PrefixNest does not modify launcher installations. A launcher can still start
an application managed by PrefixNest by running its CLI command as a custom
Linux executable.

## Before configuring a launcher

Register the executable you want to launch:

```bash
prefixnest app add my-game --prefix my-game \
  --exe 'Program Files/My Game/game.exe'
```

Check the executable path and the PrefixNest data directory. The default data
directory is `~/.local/share/prefixnest`; if you used `--data-dir` when
creating the prefix, pass the same option to the launcher command.

The basic command is:

```bash
prefixnest [--data-dir /absolute/path/to/data] app run my-game
```

PrefixNest uses the runner and prefix recorded in its metadata. It sets
`WINEPREFIX` for Wine or the Proton compatibility-data environment for Proton;
do not configure a second Wine/Proton runner in the launcher for this command.
Add game arguments after `--`, for example:

```bash
prefixnest app run my-game -- --windowed
```

## Example with Proton

Register an installed Proton or GE-Proton runner and the Steam installation
that it uses. Use the absolute path to the runner's `proton` executable:

```bash
prefixnest source add my-proton --kind proton \
  --path /absolute/path/to/Proton/proton \
  --steam-path /absolute/path/to/Steam
prefixnest base create proton-base --source my-proton
prefixnest prefix create my-proton-game --base proton-base
```

Install the game into this prefix, then use the executable path reported by
`app discover` to register it:

```bash
prefixnest app install my-proton-game /absolute/path/to/game-setup.exe
prefixnest app discover my-proton-game
prefixnest app add my-proton-game-app --prefix my-proton-game \
  --exe 'Program Files/Example Game/game.exe'
prefixnest app run my-proton-game-app
```

The path passed to `--exe` must match one of the discovered paths. PrefixNest
uses the recorded Proton runner and Steam path when launching the app. In
Lutris or Heroic, select a native/Linux launch option and configure
`prefixnest app run` as described below; do not wrap it in another Proton
runner. If using a custom data directory, pass the same `--data-dir` value
when creating the prefix and launching the app.

## Lutris

Add a game using the **Linux** runner, then set the executable to the
`prefixnest` binary (for example `~/.cargo/bin/prefixnest`). Use the following
as the command-line arguments:

```text
--data-dir /absolute/path/to/data app run my-game
```

Omit `--data-dir` when using PrefixNest's default data directory. Do not select
Wine as Lutris's runner for this entry: PrefixNest launches the recorded
runner itself.

## Heroic

Add a non-Steam game and configure it to launch a custom executable. Set the
executable to the `prefixnest` binary, then set the arguments to:

```text
--data-dir /absolute/path/to/data app run my-game
```

Omit `--data-dir` for the default. Choose a native/Linux launch option rather
than asking Heroic to wrap the command in another Wine or Proton runner.
The exact labels differ between Heroic versions.

## Troubleshooting

- Run the same command in a terminal first. PrefixNest errors are written to
  stderr; successful command output is JSON on stdout.
- Run `prefixnest doctor` to check the data filesystem and configured runner
  paths before debugging launcher settings.
- Confirm the selected application is registered with `prefixnest app list`
  and that the launcher uses the same data directory used to create it.
- If you need to launch an executable that is not registered, use
  `prefixnest prefix run PREFIX PROGRAM -- ARGUMENTS` instead. For Proton,
  PrefixNest still uses the runner recorded for that prefix.
- A launcher integration does not make the Wine prefix a security sandbox.
  Wine and Windows programs can access files outside the prefix.
