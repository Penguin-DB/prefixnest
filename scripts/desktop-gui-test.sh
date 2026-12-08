#!/usr/bin/env bash
set -euo pipefail

binary=${1:?usage: desktop-gui-test.sh /path/to/prefixnest}
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

export HOME="$work/home"
export XDG_CACHE_HOME="$work/cache"
export XDG_CONFIG_HOME="$work/config"
export XDG_DATA_HOME="$work/data"
mkdir -p "$HOME" "$XDG_CACHE_HOME" "$XDG_CONFIG_HOME" "$XDG_DATA_HOME"

"$binary" --data-dir "$work/prefixnest-data" desktop install
applications="$XDG_DATA_HOME/applications"
entry="$applications/prefixnest.desktop"
test -f "$entry"
echo "Installed generated desktop entry."

bin="$work/bin"
prefix="$work/prefixnest-data/prefixes/game"
data="$prefix/data"
mkdir -p "$bin" "$data/drive_c" "$data/dosdevices"
printf 'registry\n' > "$data/system.reg"
cat > "$bin/wine" <<'EOF'
#!/usr/bin/env bash
printf '%s\n' "$WINEPREFIX" "$@" > "$WINEPREFIX/launched"
EOF
cat > "$bin/wineserver" <<'EOF'
#!/usr/bin/env bash
exit 0
EOF
chmod 755 "$bin/wine" "$bin/wineserver"
cat > "$prefix/prefix.json" <<EOF
{
  "name": "game",
  "base": "base",
  "kind": "wine",
  "path": "$data",
  "runner": "$bin/wine",
  "steam_path": null,
  "external": null
}
EOF

installer="$work/example.exe"
printf 'fixture\n' > "$installer"
sed 's/^Terminal=true$/Terminal=false/' "$entry" \
  > "$applications/prefixnest-gui-test.desktop"
update-desktop-database "$applications"

echo "Launching the GTK/GIO desktop entry and waiting for the prefix chooser."
timeout 45s gtk-launch prefixnest-gui-test "$installer" >"$work/gtk-launch.log" 2>&1 &
launcher=$!
window=
for _ in $(seq 1 100); do
  if xdotool search --onlyvisible --name '^PrefixNest$' >"$work/windows" 2>/dev/null; then
    window=$(head -n 1 "$work/windows")
    break
  fi
  sleep 0.1
done
if [[ -z "$window" ]]; then
  cat "$work/gtk-launch.log" >&2
  wait "$launcher" || true
  echo "GTK desktop activation did not open the PrefixNest prefix chooser" >&2
  exit 1
fi

sleep 1
xdotool windowfocus --sync "$window"
xdotool key Down Return
echo "Selected the prefix; waiting for the fixture runner."
for _ in $(seq 1 100); do
  if [[ -f "$data/launched" ]]; then break; fi
  sleep 0.1
done
if ! wait "$launcher"; then
  cat "$work/gtk-launch.log" >&2
  echo "GTK desktop activation failed or timed out" >&2
  exit 1
fi
test -f "$data/launched" || {
  cat "$work/gtk-launch.log" >&2
  echo "desktop activation did not launch the Windows program in its prefix" >&2
  exit 1
}
grep -Fxq "$installer" "$data/launched"
grep -Fxq "$data" "$data/launched"

echo "GTK/GIO desktop activation opened the prefix chooser and launched the EXE."

if command -v kioclient6 >/dev/null 2>&1; then
  kio_client=kioclient6
  kbuildsycoca=kbuildsycoca6
elif command -v kioclient5 >/dev/null 2>&1; then
  kio_client=kioclient5
  kbuildsycoca=kbuildsycoca5
else
  echo "KDE KIO client is required for the desktop activation test" >&2
  exit 1
fi

printf '[Default Applications]\napplication/vnd.microsoft.portable-executable=prefixnest-gui-test.desktop;\n' \
  > "$XDG_CONFIG_HOME/mimeapps.list"
update-desktop-database "$applications"
"$kbuildsycoca" --noincremental
rm -f -- "$data/launched"

echo "Launching the KDE KIO handler and waiting for the prefix chooser."
timeout 45s "$kio_client" exec "file://$installer" \
  application/vnd.microsoft.portable-executable >"$work/kio-launch.log" 2>&1 &
launcher=$!
window=
for _ in $(seq 1 100); do
  if xdotool search --onlyvisible --name '^PrefixNest$' >"$work/windows" 2>/dev/null; then
    window=$(head -n 1 "$work/windows")
    break
  fi
  sleep 0.1
done
if [[ -z "$window" ]]; then
  cat "$work/kio-launch.log" >&2
  wait "$launcher" || true
  echo "KDE KIO activation did not open the PrefixNest prefix chooser" >&2
  exit 1
fi

sleep 1
xdotool windowfocus --sync "$window"
xdotool key Down Return
for _ in $(seq 1 100); do
  if [[ -f "$data/launched" ]]; then break; fi
  sleep 0.1
done
if ! wait "$launcher"; then
  cat "$work/kio-launch.log" >&2
  echo "KDE KIO activation failed or timed out" >&2
  exit 1
fi
test -f "$data/launched" || {
  cat "$work/kio-launch.log" >&2
  echo "KDE KIO activation did not launch the Windows program in its prefix" >&2
  exit 1
}
grep -Fxq "$installer" "$data/launched"
grep -Fxq "$data" "$data/launched"

echo "KDE KIO desktop activation opened the prefix chooser and launched the EXE."
