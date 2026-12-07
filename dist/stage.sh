#!/usr/bin/env bash
# Lays out the installed file tree, shared by every package format:
#   stage.sh <michi-editor binary> <destdir> [prefix, default /usr]
set -euo pipefail
bin=$1 dest=$2 prefix=${3:-/usr}
root=$(cd "$(dirname "$0")/.." && pwd)
id=io.github.michilinux.MichiEditor
d=$dest$prefix

install -Dm755 "$bin" "$d/bin/michi-editor"
install -Dm644 "$root/dist/$id.desktop" -t "$d/share/applications/"
install -Dm644 "$root/dist/$id.metainfo.xml" -t "$d/share/metainfo/"
install -Dm644 "$root/assets/logo.svg" "$d/share/icons/hicolor/scalable/apps/$id.svg"
# single-colour icon for notifications and trays; the shell recolours it to the theme
install -Dm644 "$root/assets/logo-symbolic-black.svg" "$d/share/icons/hicolor/symbolic/apps/$id-symbolic.svg"
install -Dm644 "$root/LICENSE" -t "$d/share/licenses/michi-editor/"
install -Dm644 "$root/README.md" -t "$d/share/doc/michi-editor/"
