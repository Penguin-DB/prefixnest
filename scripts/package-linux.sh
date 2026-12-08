#!/usr/bin/env bash
set -euo pipefail

target=${1:?usage: package-linux.sh TARGET VERSION OUTPUT_DIR}
version=${2:?usage: package-linux.sh TARGET VERSION OUTPUT_DIR}
output_dir=${3:?usage: package-linux.sh TARGET VERSION OUTPUT_DIR}

if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]]; then
  echo "invalid package version: $version" >&2
  exit 1
fi

case "$target" in
  x86_64-unknown-linux-gnu) deb_arch=amd64; rpm_arch=x86_64 ;;
  aarch64-unknown-linux-gnu) deb_arch=arm64; rpm_arch=aarch64 ;;
  *) echo "unsupported Linux target: $target" >&2; exit 1 ;;
esac

package_version=$(printf '%s' "$version" | sed 's/-/~/g')
workspace=$(cd "$(dirname "$0")/.." && pwd)
output_dir=$(mkdir -p "$output_dir" && cd "$output_dir" && pwd)
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
export SOURCE_DATE_EPOCH
SOURCE_DATE_EPOCH=$(git -C "$workspace" log -1 --format=%ct)
changelog_date=$(date -u -d "@$SOURCE_DATE_EPOCH" '+%a %b %d %Y')

for source in \
  "$workspace/target/$target/release/prefixnest" \
  "$workspace/target/man/prefixnest.1" \
  "$workspace/target/completions/prefixnest.bash" \
  "$workspace/target/completions/prefixnest.fish" \
  "$workspace/target/completions/prefixnest.zsh" \
  "$workspace/README.md" \
  "$workspace/CHANGELOG.md" \
  "$workspace/LICENSE-MIT" \
  "$workspace/LICENSE-APACHE"; do
  test -f "$source" || {
    echo "required release file is missing: $source" >&2
    exit 1
  }
done

stage="$work/root"
mkdir -p \
  "$stage/DEBIAN" \
  "$stage/usr/bin" \
  "$stage/usr/share/doc/prefixnest" \
  "$stage/usr/share/man/man1" \
  "$stage/usr/share/bash-completion/completions" \
  "$stage/usr/share/fish/vendor_completions.d" \
  "$stage/usr/share/zsh/site-functions"
install -m 755 "$workspace/target/$target/release/prefixnest" "$stage/usr/bin/prefixnest"
install -m 644 "$workspace/target/man/prefixnest.1" "$stage/usr/share/man/man1/prefixnest.1"
install -m 644 "$workspace/target/completions/prefixnest.bash" \
  "$stage/usr/share/bash-completion/completions/prefixnest"
install -m 644 "$workspace/target/completions/prefixnest.fish" \
  "$stage/usr/share/fish/vendor_completions.d/prefixnest.fish"
install -m 644 "$workspace/target/completions/prefixnest.zsh" \
  "$stage/usr/share/zsh/site-functions/_prefixnest"
install -m 644 "$workspace/README.md" "$workspace/CHANGELOG.md" \
  "$workspace/LICENSE-MIT" "$workspace/LICENSE-APACHE" \
  "$stage/usr/share/doc/prefixnest/"

cat > "$stage/DEBIAN/control" <<EOF
Package: prefixnest
Version: $package_version
Section: utils
Priority: optional
Architecture: $deb_arch
Maintainer: Penguin-DB
Depends: libc6 (>= 2.35), liblzma5
Description: Space-efficient Wine and Proton prefix manager
 PrefixNest creates independent Wine and Proton environments from reusable
 base prefixes using filesystem reflinks.
EOF
chmod 755 "$stage/DEBIAN"
chmod 644 "$stage/DEBIAN/control"
deb="$output_dir/prefixnest_${package_version}_${deb_arch}.deb"
dpkg-deb --root-owner-group --build "$stage" "$deb"

rpmbuild_top="$work/rpmbuild"
mkdir -p "$rpmbuild_top"/{BUILD,BUILDROOT,RPMS,SOURCES,SPECS,SRPMS}
spec="$rpmbuild_top/SPECS/prefixnest.spec"
cat > "$spec" <<EOF
Name: prefixnest
Version: $package_version
Release: 1%{?dist}
Summary: Space-efficient Wine and Proton prefix manager
License: MIT OR Apache-2.0
URL: https://github.com/Penguin-DB/prefixnest
BuildArch: $rpm_arch
Requires: glibc >= 2.35
Requires: xz-libs

%description
PrefixNest creates independent Wine and Proton environments from reusable
base prefixes using filesystem reflinks.

%prep

%build

%install
mkdir -p "%{buildroot}/usr/bin" "%{buildroot}/usr/share"
cp -a "$stage/usr/bin" "%{buildroot}/usr/"
cp -a "$stage/usr/share/doc" "%{buildroot}/usr/share/"
cp -a "$stage/usr/share/man" "%{buildroot}/usr/share/"
cp -a "$stage/usr/share/bash-completion" "%{buildroot}/usr/share/"
cp -a "$stage/usr/share/fish" "%{buildroot}/usr/share/"
cp -a "$stage/usr/share/zsh" "%{buildroot}/usr/share/"

%files
%{_bindir}/prefixnest
%license /usr/share/doc/prefixnest/LICENSE-MIT
%license /usr/share/doc/prefixnest/LICENSE-APACHE
%doc /usr/share/doc/prefixnest/README.md
%doc /usr/share/doc/prefixnest/CHANGELOG.md
%{_mandir}/man1/prefixnest.1*
/usr/share/bash-completion/completions/prefixnest
/usr/share/fish/vendor_completions.d/prefixnest.fish
/usr/share/zsh/site-functions/_prefixnest

%changelog
* $changelog_date PrefixNest maintainers - $package_version-1
- Package release
EOF
rpmbuild --define "_topdir $rpmbuild_top" -bb "$spec"
rpm=$(find "$rpmbuild_top/RPMS" -type f -name '*.rpm' -print -quit)
test -n "$rpm"
install -m 644 "$rpm" "$output_dir/prefixnest-${package_version}-${target}.rpm"

printf '%s\n' "$deb" "$output_dir/prefixnest-${package_version}-${target}.rpm"
