# PrefixNest

[Česky](docs/README.cs.md)

PrefixNest is a Linux CLI for creating separate Wine and Proton environments
from reusable base prefixes. New prefixes use filesystem reflinks: unchanged
file data is shared, while writes are private to each copy. No background
service or mount is needed.

This is an early version. It manages its own bases and prefixes; it does not
modify existing launcher installations or automatically integrate with them.
A Wine prefix is **not a security sandbox**. Wine, Proton and Windows programs
can access files outside the prefix, including paths exposed by its symlinks.

## Requirements

- Linux, Rust and Cargo to build, and GNU `cp` at runtime.
- A filesystem and mount configuration supporting reflinks for both the base
  and prefix on the same filesystem. Btrfs is one example. No ordinary-copy
  fallback is used.
- A local Wine or Proton runner, or a trusted runner archive. Proton also needs
  a Steam installation path and its runtime dependencies.
- `/proc/self/mountinfo` for safe removal; external prefix creation requires
  Linux `renameat2` with filesystem support for `RENAME_NOREPLACE`.

Build with `cargo build --release`; the executable is
`target/release/prefixnest`. Successful commands print JSON to stdout; progress
and errors go to stderr. Initialization output is kept in the base's log.
Success exits with code 0; errors are nonzero.

With GNU Make, use `make` for a debug build, `make release` for a release build,
and `make install` to install the CLI via Cargo (by default into `~/.cargo/bin`).
`make check` runs formatting checks, Clippy and tests; `make fmt` formats the
code, and `make clean` removes Cargo build artifacts. The individual checks are
also available as `make fmt-check`, `make lint` and `make test`.

## Configuration

Create `~/.config/prefixnest/config.json` (or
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
absolute `path` or HTTPS `url`. URL sources require a SHA-256 digest and a
tar archive compressed with gzip, xz or zstd; `subpath` selects a file or
directory within it. Compression is detected from the archive contents.
Downloads are limited to 8 GiB and extracted entries to 16 GiB and one million
entries. Special files and unsupported global PAX metadata are rejected.
Checksums verify the downloaded bytes, not the publisher's identity: obtain
the digest separately from a trusted source. Downloaded archives are cached
by digest under the data directory and reused without rechecking extracted
files; protect this directory from unwanted modifications. Sources and runners
can contain executable code: only use those you trust.

Initialization and the subsequent wineserver wait each have the configured
timeout (300 seconds by default). Runner output is written to `runner.log` in
the base directory. If initialization fails or times out, the incomplete base is
retained because Wine processes may still be running. Stop those processes and
inspect the directory before removing it manually.

`wine` and `proton` sources select the runner executable used to initialize a
new base. `wine-base` and `proton-base` import a prepared directory and require
`runner` to name a configured source of the corresponding type. A Wine base is
the prefix directory itself; a Proton base is the entire compatibility-data
directory containing `pfx` and Proton's metadata. Close all programs using an
imported prefix before copying it. PrefixNest checks basic structure, but cannot
verify that an imported base matches the declared runner or is free of
game-specific data. Importing a base uses a normal copy and may require its full
size in free space; reflinks are required when creating game prefixes.

Pin runner versions and retain their files: metadata records their paths, not a
verified version of every runner file. Updating or deleting a runner in place
can affect existing prefixes. Changing a source configuration does not update
existing bases or prefixes. Base metadata records the source names and
configured archive digests, but not a hash of a local runner.

### Managing sources and browsing releases

```bash
prefixnest source add system-wine --kind wine --path /usr/bin/wine
prefixnest source list
prefixnest source remove system-wine

prefixnest catalog list ge-proton
prefixnest catalog list wine-kron4ek --page 2
prefixnest catalog add my-proton --family ge-proton --tag GE-Proton10-1 \
  --asset GE-Proton10-1.tar.gz --subpath GE-Proton10-1/proton \
  --steam-path /absolute/path/to/Steam
```

`source add` also accepts `--url`, `--sha256`, `--subpath`, `--runner`
and `--steam-path` as appropriate for the source kind. It does not download
the source. Removal changes only configuration, not existing bases, prefixes,
runner files or the download cache; it refuses to remove a runner referenced
by a configured base source. Config updates are locked and atomic. A symlink
configuration file or unknown configuration fields are rejected when editing.

The catalog lists GitHub Releases for GE-Proton and Kron4ek Wine in pages of
30. Choose an exact tag and archive asset from its output, and supply the
runner's relative path inside that archive as `--subpath`. The example above
is illustrative; check the current listing and archive layout. `catalog add`
registers the asset's GitHub-provided SHA-256 and refuses assets without one.
This digest is not an independent publisher signature; verify it separately if
publisher authenticity matters. Download and extraction happen on base creation.

## Usage

```bash
prefixnest base create wine-base --source system-wine
prefixnest prefix create my-game --base wine-base
prefixnest base list
prefixnest prefix list
```

By default the data directory is `~/.local/share/prefixnest`, or
`$XDG_DATA_HOME/prefixnest`. Use `--config /absolute/config.json` and
`--data-dir /absolute/data` to choose other locations. Choose the data
directory on the filesystem where the prefixes should live. PrefixNest does not
move an existing prefix.

To create a prefix elsewhere on the same reflink-capable filesystem:

```bash
prefixnest prefix create my-game --base wine-base --path /absolute/path/to/my-game
```

The parent must already exist and the target must not exist, including as a
symlink. The path names the Wine prefix directory or the **whole** Proton
compatibility-data directory, not its `pfx` subdirectory. PrefixNest clones
into a temporary sibling and publishes it without replacing an existing
target. A failed operation after publication retains the directory and reports
its location for manual inspection.

`prefix create` returns JSON containing `path`, `kind`, `runner`, `base` and
`steam_path`. For Wine, set `WINEPREFIX` to `path` when launching with the
recorded runner. For Proton, `path` is `pfx`; set `STEAM_COMPAT_DATA_PATH` to
its parent directory and `STEAM_COMPAT_CLIENT_INSTALL_PATH` to `steam_path`,
then use the recorded Proton runner. Actual launcher/runtime integration may
require additional environment settings.

Close all programs using the environment before deleting it:

```bash
prefixnest prefix remove my-game --yes
prefixnest base remove wine-base --yes
```

Removing a prefix stored in the managed data directory deletes everything
inside it, including games and saves. For a prefix created with `--path`,
ordinary removal only unregisters it and leaves its files untouched. To delete
those files as well, use `prefixnest prefix remove my-game --delete-files --yes`.
File deletion checks the original external directory's identity, refuses
mounts at or below it, and checks the associated wineserver. A base cannot be
removed while referenced by a managed prefix.

The checks cannot prevent another process from starting Wine, replacing paths,
or changing mounts concurrently; keep the environment closed and do not modify
its directories or mounts during PrefixNest operations. The runner must remain
available for wineserver checks. Unregistering an external prefix without
deleting files does not perform those checks.

The base must remain unchanged while copies are being created. PrefixNest
serializes its own operations, but cannot prevent other programs from changing
the base. If initialization or copying is interrupted, an incomplete directory
may need manual inspection and cleanup before reusing its name.

## Tests

Unit tests are in `tests/unit/`; CLI and runtime integration tests are in
`tests/`. Run `cargo test`. Tests requiring actual reflinks skip that part when the
temporary filesystem lacks support; set `TMPDIR` to a directory on Btrfs to
exercise it. The ignored `reflink_shares_physical_extents` test additionally
requires `filefrag`. Ignored runtime tests require `PREFIXNEST_TEST_WINE`, or
`PREFIXNEST_TEST_PROTON` and `PREFIXNEST_TEST_STEAM`; they use isolated
temporary homes and data directories. The Proton test makes a reflinked runner
copy so that Proton's startup maintenance does not modify the installed build.
