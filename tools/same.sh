#!/bin/bash
# The files in virtax/ are there to be read: checks that they are the ones that the patch adds.
#   tools/same.sh              fails if any differs
#   tools/same.sh SOURCE       writes the patch and the files anew from virtax's source with Timechamber in it
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
version=$(cat "$here/virtax/VERSION")
patch=$here/virtax/$version.patch
monitor=worker/vmm/src/vm
files=(
    chamber.rs=$monitor/chamber.rs clocks.rs=$monitor/clocks.rs leap.rs=$monitor/leap.rs group.rs=$monitor/group.rs
    talk.rs=$monitor/talk.rs sealed.rs=$monitor/sealed.rs wire.rs=$monitor/wire.rs pings.rs=$monitor/virtio/vsock/pings.rs
    leap_tests.rs=$monitor/leap_tests.rs group_tests.rs=$monitor/group_tests.rs talk_tests.rs=$monitor/talk_tests.rs
    sealed_tests.rs=$monitor/sealed_tests.rs
    skip.proto=machine/proto/virtax/machine/skip.proto worker-skip.rs=worker/bin/src/skip.rs vx-skip.rs=cli/src/skip.rs
)
if [ -n "${1:-}" ]; then
    git -C "$1" add -AN .
    git -C "$1" diff --binary "v$version" > "$patch"
    for file in "${files[@]}"; do cp "$1/${file#*=}" "$here/virtax/${file%%=*}"; done
fi
tree=$(mktemp -d)
trap 'rm -rf "$tree"' EXIT
git -C "$tree" init -q
git -C "$tree" config core.autocrlf false
git -C "$tree" apply "${files[@]/#*=/--include=}" "$patch"
for file in "${files[@]}"; do cmp "$here/virtax/${file%%=*}" "$tree/${file#*=}"; done
echo "$(basename "$patch") adds what is in virtax/"
