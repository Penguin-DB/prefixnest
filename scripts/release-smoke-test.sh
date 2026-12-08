#!/usr/bin/env bash
set -euo pipefail

tag=${1:?usage: release-smoke-test.sh vX.Y.Z}
repo=${GITHUB_REPOSITORY:?GITHUB_REPOSITORY must be set}
original_home=${HOME:?HOME must be set}
export RUSTUP_HOME=${RUSTUP_HOME:-"$original_home/.rustup"}
export GH_CONFIG_DIR=${GH_CONFIG_DIR:-"$original_home/.config/gh"}

if [[ "$tag" == *-* ]]; then
  echo "Release smoke tests run for stable releases only: $tag" >&2
  exit 1
fi

work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

previous_tag=
while IFS= read -r candidate; do
  [[ "$candidate" == "$tag" ]] && continue
  archive="prefixnest-${candidate}-x86_64-unknown-linux-gnu.tar.gz"
  assets=$(gh release view "$candidate" --repo "$repo" --json assets)
  if jq -e --arg archive "$archive" \
    'any(.assets[]; .name == $archive)' <<<"$assets" >/dev/null; then
    previous_tag=$candidate
    break
  fi
done < <(
  gh release list --repo "$repo" --limit 100 --json tagName,isDraft,isPrerelease \
    --jq '.[] | select(.isDraft == false and .isPrerelease == false) | .tagName'
)

if [[ -z "$previous_tag" ]]; then
  echo "::notice::No earlier stable x86_64 release archive is available; skipping upgrade smoke test."
  exit 0
fi

previous_version=${previous_tag#v}
archive="prefixnest-${previous_tag}-x86_64-unknown-linux-gnu.tar.gz"
mkdir -p "$work/archive" "$work/home/.local/bin"
gh release download "$previous_tag" --repo "$repo" \
  --pattern "$archive" --pattern SHA256SUMS --dir "$work/archive"
awk -v archive="$archive" '$2 == archive { print; found = 1 } END { exit !found }' \
  "$work/archive/SHA256SUMS" >"$work/archive/SHA256SUMS.expected"
(cd "$work/archive" && sha256sum --check SHA256SUMS.expected)
tar -xzf "$work/archive/$archive" -C "$work/archive" --no-same-owner
install -m 755 \
  "$work/archive/prefixnest-${previous_tag}-x86_64-unknown-linux-gnu/bin/prefixnest" \
  "$work/home/.local/bin/prefixnest"

export HOME="$work/home"
binary="$HOME/.local/bin/prefixnest"
assert_version() {
  local executable=$1 expected=$2 actual
  actual=$("$executable" --version)
  test "$actual" = "prefixnest $expected" || {
    echo "Expected prefixnest $expected, got: $actual" >&2
    return 1
  }
}

assert_version "$binary" "$previous_version"
"$binary" version --check |
  jq -e --arg version "${tag#v}" '.latest == $version' >/dev/null
"$binary" upgrade --method binary --yes
assert_version "$binary" "${tag#v}"
"$binary" rollback --version "$previous_version" --method binary --yes
assert_version "$binary" "$previous_version"
"$binary" upgrade --method binary --yes
assert_version "$binary" "${tag#v}"

export CARGO_HOME="$work/cargo-home"
cargo install --git "https://github.com/$repo.git" --tag "$previous_tag" \
  --locked --root "$CARGO_HOME"
cargo_binary="$CARGO_HOME/bin/prefixnest"
assert_version "$cargo_binary" "$previous_version"
"$cargo_binary" upgrade --method cargo --yes
assert_version "$cargo_binary" "${tag#v}"
"$cargo_binary" rollback --version "$previous_version" --method cargo --yes
assert_version "$cargo_binary" "$previous_version"

echo "Release smoke test passed for $previous_tag -> $tag (binary and Cargo)."
