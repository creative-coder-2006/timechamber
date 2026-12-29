#!/bin/bash
# Checks that the files in virtax/, which are there to be read, are the ones that the patch adds.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
tree=$(mktemp -d)
trap 'rm -rf "$tree"' EXIT
git -C "$tree" init -q
git -C "$tree" config core.autocrlf false
files=(chamber.rs leap.rs wire.rs wire_tests.rs)
git -C "$tree" apply "${files[@]/#/--include=worker/vmm/src/vm/}" "$here/virtax/time-control.patch"
for file in "${files[@]}"; do
    cmp "$here/virtax/$file" "$tree/worker/vmm/src/vm/$file"
done
echo "virtax/ is what the patch adds"
