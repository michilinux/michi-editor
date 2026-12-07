#!/usr/bin/env bash
# michi-editor-<version>-x86_64.AppImage. The window system libraries and fontconfig come from the host, as with
# the other formats. Needs appimagetool on PATH, or APPIMAGETOOL pointing at it.
#   appimage.sh <michi-editor binary> <output dir>
set -euo pipefail
bin=$1 out=$2
root=$(cd "$(dirname "$0")/../.." && pwd)
ver=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)
id=io.github.michilinux.MichiEditor
tool=${APPIMAGETOOL:-appimagetool}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

app=$work/MichiEditor.AppDir
"$root/dist/stage.sh" "$bin" "$app" /usr
ln -s "usr/share/applications/$id.desktop" "$app/$id.desktop"
cp "$root/assets/logo.svg" "$app/$id.svg"
ln -s "$id.svg" "$app/.DirIcon"
cat >"$app/AppRun" <<'RUN'
#!/bin/sh
here=$(dirname "$(readlink -f "$0")")
exec "$here/usr/bin/michi-editor" "$@"
RUN
chmod +x "$app/AppRun"

mkdir -p "$out"
dest=$out/michi-editor-$ver-x86_64.AppImage
ARCH=x86_64 "$tool" --appimage-extract-and-run "$app" "$dest" >/dev/null
echo "$dest"
