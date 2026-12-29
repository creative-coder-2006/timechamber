#!/bin/bash
# Checks that the files in virtax/, which are there to be read, are the ones that every patch adds.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
files=(chamber.rs leap.rs wire.rs wire_tests.rs)
for patch in "$here"/virtax/*.patch; do
    tree=$(mktemp -d)
    git -C "$tree" init -q
    git -C "$tree" config core.autocrlf false
    git -C "$tree" apply "${files[@]/#/--include=worker/vmm/src/vm/}" "$patch"
    for file in "${files[@]}"; do
        cmp "$here/virtax/$file" "$tree/worker/vmm/src/vm/$file"
    done
    rm -rf "$tree"
    echo "$(basename "$patch") adds what is in virtax/"
done
[ -e "$here/virtax/$(cat "$here/virtax/VERSION").patch" ]
