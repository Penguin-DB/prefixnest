#!/usr/bin/env bash
set -euo pipefail

target=${1:?usage: verify-reproducible-build.sh TARGET}
workspace=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
copy="$work/source-copy"
mkdir -p "$copy"

tar -C "$workspace" --exclude=.git --exclude=target --exclude=dist -cf - . |
  tar -C "$copy" -xf -

export SOURCE_DATE_EPOCH
SOURCE_DATE_EPOCH=$(git -C "$workspace" log -1 --format=%ct)
export TZ=UTC
export LC_ALL=C
export RUSTFLAGS="--remap-path-prefix=$workspace=/usr/src/prefixnest --remap-path-prefix=$copy=/usr/src/prefixnest"

cargo build --locked --release --target "$target"
first="$workspace/target/$target/release/prefixnest"
second_target="$work/second-target"
(cd "$copy" && CARGO_TARGET_DIR="$second_target" cargo build --locked --release --target "$target")
second="$second_target/$target/release/prefixnest"

cmp --silent "$first" "$second" || {
  echo "release binaries differ when built from distinct source paths" >&2
  sha256sum "$first" "$second" >&2
  exit 1
}
sha256sum "$first"
