# Installation

[Česky](README.cs.md) · [README](../README.md)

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
