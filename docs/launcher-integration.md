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
- Confirm the selected application is registered with `prefixnest app list`
  and that the launcher uses the same data directory used to create it.
- If you need to launch an executable that is not registered, use
  `prefixnest prefix run PREFIX PROGRAM -- ARGUMENTS` instead. For Proton,
  PrefixNest still uses the runner recorded for that prefix.
- A launcher integration does not make the Wine prefix a security sandbox.
  Wine and Windows programs can access files outside the prefix.
