#!/usr/bin/env bash
# michi-editor_<version>-1_amd64.deb
#   deb.sh <michi-editor binary> <output dir>
set -euo pipefail
bin=$1 out=$2
root=$(cd "$(dirname "$0")/../.." && pwd)
ver=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)
ver=${ver/-/\~}   # 0.1.0-rc1 is 0.1.0~rc1: a pre-release sorts before the release
maintainer='Mauricio Cerón Medina <ceron.maw@gmail.com>'
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

deb=$work/deb
"$root/dist/stage.sh" "$bin" "$deb" /usr
# Debian keeps the licence in the doc directory
install -Dm644 "$root/LICENSE" "$deb/usr/share/doc/michi-editor/copyright"
rm -r "$deb/usr/share/licenses"

# what the binary opens at run time: the window system libraries, and fc-match for the desktop's font
depends="libc6, libwayland-client0, libxkbcommon0, libxkbcommon-x11-0, libx11-6, libx11-xcb1, libxcb1, libxcursor1, libxi6, fontconfig"
mkdir "$deb/DEBIAN"
cat >"$deb/DEBIAN/control" <<CONTROL
Package: michi-editor
Version: $ver-1
Architecture: amd64
Maintainer: $maintainer
Installed-Size: $(du -sk "$deb/usr" | cut -f1)
Depends: $depends
Section: editors
Priority: optional
Homepage: https://github.com/michilinux/michi-editor
Description: Plain-text editor for configuration files and Markdown
 A light, fast editor for INI/CONF, TOML, JSON, YAML and Markdown, themed with
 Michi Carbonfox. It draws on the CPU and needs no GPU drivers.
CONTROL
mkdir -p "$out"
# GitHub turns a ~ in an asset name into a ., which would break SHA256SUMS, so the file name has a - instead
file=$out/michi-editor_${ver/\~/-}-1_amd64.deb
dpkg-deb --root-owner-group -Zxz --build "$deb" "$file"
echo "$file"
