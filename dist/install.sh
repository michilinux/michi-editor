#!/bin/sh
# Installs michi-editor from a GitHub release, without a package manager:
#
#   curl -fsSL https://github.com/michilinux/michi-editor/releases/latest/download/install.sh | sh
#   curl -fsSL https://github.com/michilinux/michi-editor/releases/latest/download/install.sh | sudo sh -s -- --prefix /usr/local
#   sh install.sh --version 0.1.0                          # a given version
#   sh install.sh --uninstall                             # removes what this script installed
#
# It downloads michi-editor-<version>-x86_64.tar.gz and SHA256SUMS from the release, checks the checksum,
# and copies the tarball's usr/ tree under the prefix. Nothing else is touched. --from <dir> installs from
# a local folder holding the same two files, for testing or offline use.
set -eu

repo=michilinux/michi-editor
prefix=$HOME/.local
version=
from=
uninstall=0

die() { echo "install.sh: $*" >&2; exit 1; }

while [ $# -gt 0 ]; do
  case $1 in
    --prefix) [ $# -ge 2 ] || die "--prefix needs a directory"; prefix=$2; shift 2 ;;
    --version) [ $# -ge 2 ] || die "--version needs a version"; version=${2#v}; shift 2 ;;
    --from) [ $# -ge 2 ] || die "--from needs a directory"; from=$2; shift 2 ;;
    --uninstall) uninstall=1; shift ;;
    -h | --help) echo 'usage: install.sh [--version V] [--prefix DIR] [--from DIR] [--uninstall]'; exit 0 ;;
    *) die "unknown option: $1" ;;
  esac
done

manifest=$prefix/share/michi-editor/installed-files

if [ "$uninstall" = 1 ]; then
  [ -f "$manifest" ] || die "nothing to uninstall: $manifest not found"
  while IFS= read -r f; do
    rm -f "$prefix/$f"
  done <"$manifest"
  rm -f "$manifest"
  rmdir "$prefix/share/michi-editor" 2>/dev/null || true
  echo "michi-editor removed from $prefix"
  exit 0
fi

[ "$(uname -m)" = x86_64 ] || die "only x86_64 packages are published"
for tool in tar sha256sum; do
  command -v "$tool" >/dev/null 2>&1 || die "$tool is needed"
done

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

if [ -n "$from" ]; then
  [ -n "$version" ] || die "--from needs --version"
  cp "$from/SHA256SUMS" "$work/"
else
  command -v curl >/dev/null 2>&1 || die "curl is needed to download the release"
  if [ -z "$version" ]; then
    # the latest release is the one GitHub redirects /releases/latest to; pre-releases are never "latest"
    tag=$(curl -fsSIL -o /dev/null -w '%{url_effective}' "https://github.com/$repo/releases/latest")
    version=${tag##*/v}
    if [ -z "$version" ] || [ "$version" = "$tag" ]; then die "could not find the latest version"; fi
  fi
  base=https://github.com/$repo/releases/download/v$version
  curl -fsSL -o "$work/SHA256SUMS" "$base/SHA256SUMS"
fi

name=michi-editor-$version-x86_64.tar.gz
if [ -n "$from" ]; then
  cp "$from/$name" "$work/"
else
  curl -fsSL -o "$work/$name" "$base/$name"
fi

# only the lines for this tarball are checked, so the other release files may be absent
(cd "$work" && grep -F "  $name" SHA256SUMS | sha256sum -c -) >/dev/null 2>&1 \
  || die "$name does not match SHA256SUMS: not installed"

tar -xzf "$work/$name" -C "$work"
tree=$work/michi-editor-$version-x86_64/usr
[ -x "$tree/bin/michi-editor" ] || die "the tarball has no bin/michi-editor"

mkdir -p "$prefix" "$prefix/share/michi-editor"
(cd "$tree" && find . -type f) | sed 's|^\./||' >"$work/files"
(cd "$tree" && cp -r . "$prefix/")
cp "$work/files" "$manifest"

echo "michi-editor $version installed in $prefix"
case ":$PATH:" in
  *":$prefix/bin:"*) ;;
  *) echo "add $prefix/bin to your PATH to run it" ;;
esac
