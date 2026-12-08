#!/usr/bin/env bash
set -euo pipefail

binary=${1:?usage: desktop-integration-test.sh /path/to/prefixnest}
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

export HOME="$work/home"
export XDG_CACHE_HOME="$work/cache"
export XDG_CONFIG_HOME="$work/config"
export XDG_DATA_HOME="$work/data"
mkdir -p "$HOME" "$XDG_CACHE_HOME" "$XDG_CONFIG_HOME"

"$binary" --data-dir "$work/prefixnest-data" desktop install
entry="$XDG_DATA_HOME/applications/prefixnest.desktop"
test -f "$entry"
desktop-file-validate "$entry"
update-desktop-database "$XDG_DATA_HOME/applications"

mime_info=$(gio mime application/x-msi)
grep -Fq 'prefixnest.desktop' <<<"$mime_info"

if command -v kbuildsycoca6 >/dev/null 2>&1; then
  dbus-run-session -- kbuildsycoca6 --noincremental
elif command -v kbuildsycoca5 >/dev/null 2>&1; then
  dbus-run-session -- kbuildsycoca5 --noincremental
fi

echo "Desktop entry validated and registered for Open With."
