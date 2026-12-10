# Changelog

Notable changes to PrefixNest are documented here.

## Unreleased

## [0.4.0] - 2026-12-10

### Added

- `prefixnest quickstart` creates or reuses a base and prefix and can install,
  register, and launch an application in one command.
- World of Warcraft examples for standalone Wine and GE-Proton setups.

### Changed

- Split the README into installation, getting-started, configuration and usage
  guides in English and Czech.

## [0.3.0] - 2026-12-08

### Added

- Compressed backups and safe new-name restores for managed prefixes.
- Debian and RPM release packages, a CycloneDX SBOM, and byte-for-byte
  reproducible executable-build verification.
- GTK/GIO desktop activation tests and prefix runner diagnostics.

### Changed

- Pin GitHub Actions to immutable commits and update them with Dependabot.

## [0.2.4] - 2026-12-08

### Fixed

- Install the XZ development library in the Ubuntu 24.04 desktop CI job.
- Run the full release upgrade and rollback smoke test from the
  authenticated-API baseline.

## [0.2.3] - 2026-12-08

### Fixed

- Use optional `GH_TOKEN` or `GITHUB_TOKEN` credentials for GitHub API
  requests to avoid anonymous rate limits.
- Bootstrap the post-release smoke test when upgrading from a release that
  predates authenticated API requests.

## [0.2.2] - 2026-12-08

### Added

- Post-release smoke tests for binary and Cargo upgrade and rollback.
- Desktop-entry and Open With MIME-registration checks on Ubuntu 22.04 and
  24.04.

## [0.2.1] - 2026-12-08

### Fixed

- Specify the repository when publishing releases from the workflow.

## [0.2.0] - 2026-12-08

### Added

- Beginner-focused example for setting up separate game prefixes.
- `prefixnest doctor` checks data-directory reflinks, mount information,
  configured runner sources, and optional component tools.
- GitHub Actions releases for x86_64 and ARM64, with signed build attestations.
- Proton examples for launching applications through Lutris and Heroic.
- `version`, `version --check`, and explicit binary or Cargo upgrades.
- Opt-in prerelease updates and rollback to a specific older release.
- Opt-in desktop integration for opening EXE and MSI files in a chosen prefix.

### Changed

- External prefix deletion is anchored to open directory handles, avoids
  following symlinks, and checks mount IDs while walking the tree.

## [0.1.0] - 2026-12-08

### Added

- Manage Wine and Proton sources, reusable bases, and reflinked game prefixes.
- Import prepared bases and register pinned runner releases from the catalog.
- Install Winetricks components, discover and register applications, and run
  them with their recorded runner.
- Generate shell completions and a man page; includes Lutris and Heroic
  integration guides.
- Cargo package metadata, MIT OR Apache-2.0 licensing, and GitHub Actions CI.
