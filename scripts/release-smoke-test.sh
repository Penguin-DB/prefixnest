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

prepare_archive() {
  local release_tag=$1
  local directory=$2
  local archive="prefixnest-${release_tag}-x86_64-unknown-linux-gnu.tar.gz"
  mkdir -p "$directory"
  gh release download "$release_tag" --repo "$repo" \
    --pattern "$archive" --pattern SHA256SUMS --dir "$directory"
  awk -v archive="$archive" '$2 == archive { print; found = 1 } END { exit !found }' \
    "$directory/SHA256SUMS" >"$directory/SHA256SUMS.expected"
  (cd "$directory" && sha256sum --check SHA256SUMS.expected)
  tar -xzf "$directory/$archive" -C "$directory" --no-same-owner
}

version_at_least() {
  local minimum=$1
  local version=$2
  [[ "$(printf '%s\n%s\n' "$version" "$minimum" | sort -V | head -n1)" == "$minimum" ]]
}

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
prepare_archive "$previous_tag" "$work/previous"
mkdir -p "$work/home/.local/bin"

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

bootstrap=false
if version_at_least 0.2.3 "$previous_version"; then
  install -m 755 \
    "$work/previous/prefixnest-${previous_tag}-x86_64-unknown-linux-gnu/bin/prefixnest" \
    "$binary"
  assert_version "$binary" "$previous_version"
else
  bootstrap=true
  echo "::notice::Previous release $previous_tag predates authenticated API requests; validating the new release before enabling full upgrade cycles."
  prepare_archive "$tag" "$work/current"
  install -m 755 \
    "$work/current/prefixnest-${tag}-x86_64-unknown-linux-gnu/bin/prefixnest" \
    "$binary"
  assert_version "$binary" "${tag#v}"
fi

"$binary" version --check |
  jq -e --arg version "${tag#v}" '.latest == $version' >/dev/null
if [[ "$bootstrap" == true ]]; then
  "$binary" upgrade --method binary --yes |
    jq -e --arg version "${tag#v}" '.version == $version and .upgraded == false' >/dev/null
  "$binary" rollback --version "$previous_version" --method binary --yes
  assert_version "$binary" "$previous_version"
else
  "$binary" upgrade --method binary --yes
  assert_version "$binary" "${tag#v}"
  "$binary" rollback --version "$previous_version" --method binary --yes
  assert_version "$binary" "$previous_version"
  "$binary" upgrade --method binary --yes
  assert_version "$binary" "${tag#v}"
fi

export CARGO_HOME="$work/cargo-home"
cargo_tag=$previous_tag
cargo_version=$previous_version
if [[ "$bootstrap" == true ]]; then
  cargo_tag=$tag
  cargo_version=${tag#v}
fi
cargo install --git "https://github.com/$repo.git" --tag "$cargo_tag" \
  --locked --root "$CARGO_HOME"
cargo_binary="$CARGO_HOME/bin/prefixnest"
assert_version "$cargo_binary" "$cargo_version"
if [[ "$bootstrap" == true ]]; then
  "$cargo_binary" upgrade --method cargo --yes |
    jq -e --arg version "${tag#v}" '.version == $version and .upgraded == false' >/dev/null
  "$cargo_binary" rollback --version "$previous_version" --method cargo --yes
  assert_version "$cargo_binary" "$previous_version"
else
  "$cargo_binary" upgrade --method cargo --yes
  assert_version "$cargo_binary" "${tag#v}"
  "$cargo_binary" rollback --version "$previous_version" --method cargo --yes
  assert_version "$cargo_binary" "$previous_version"
fi

echo "Release smoke test passed for $previous_tag -> $tag (binary and Cargo)."
