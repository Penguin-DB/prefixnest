# Changelog

Notable changes to PrefixNest are documented here.

## [Unreleased]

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
