#!/usr/bin/env bash
# michi-editor-<version>-x86_64.tar.gz: the install tree under one directory, to unpack into / or /usr/local.
#   tarball.sh <michi-editor binary> <output dir>
set -euo pipefail
bin=$1 out=$2
root=$(cd "$(dirname "$0")/../.." && pwd)
ver=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)
name=michi-editor-$ver-x86_64
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

"$root/dist/stage.sh" "$bin" "$work/$name" /usr
mkdir -p "$out"
tar -C "$work" --owner=0 --group=0 -czf "$out/$name.tar.gz" "$name"
echo "$out/$name.tar.gz"
