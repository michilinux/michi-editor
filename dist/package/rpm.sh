#!/usr/bin/env bash
# michi-editor-<version>-1.x86_64.rpm
#   rpm.sh <michi-editor binary> <output dir>
set -euo pipefail
bin=$1 out=$2
root=$(cd "$(dirname "$0")/../.." && pwd)
ver=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)
ver=${ver/-/\~}   # rpm forbids "-" in Version; ~ sorts a pre-release before the release
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

"$root/dist/stage.sh" "$bin" "$work/stage" /usr
rpmbuild -bb "$root/dist/michi-editor.spec" \
  --define "_topdir $work/rpm" \
  --define "pkgversion $ver" \
  --define "source_date_epoch_from_changelog 0" \
  --define "stagedir $work/stage" >/dev/null
mkdir -p "$out"
cp "$work"/rpm/RPMS/x86_64/michi-editor-"$ver"-1.*.rpm "$out/"
ls "$out"/michi-editor-"$ver"-1.*.rpm
