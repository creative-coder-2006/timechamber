#!/bin/bash
# The files in virtax/ are there to be read: checks that they are the ones that each patch adds. There is one for every
# release of virtax that Timechamber is for, and they differ only in what they change in virtax's own files.
#   tools/same.sh              fails if any differs
#   tools/same.sh SOURCE...    writes patches and files anew from virtax's sources with Timechamber in them, one for each release
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
monitor=worker/vmm/src/vm
files=(
    chamber.rs=$monitor/chamber.rs clocks.rs=$monitor/clocks.rs leap.rs=$monitor/leap.rs group.rs=$monitor/group.rs
    talk.rs=$monitor/talk.rs sealed.rs=$monitor/sealed.rs wire.rs=$monitor/wire.rs pings.rs=$monitor/virtio/vsock/pings.rs
    leap_tests.rs=$monitor/leap_tests.rs group_tests.rs=$monitor/group_tests.rs talk_tests.rs=$monitor/talk_tests.rs
    sealed_tests.rs=$monitor/sealed_tests.rs
    skip.proto=machine/proto/virtax/machine/skip.proto worker-skip.rs=worker/bin/src/skip.rs vx-skip.rs=cli/src/skip.rs
)
for source in "$@"; do
    release=$(git -C "$source" describe --tags --abbrev=0)
    git -C "$source" add -AN .
    git -C "$source" diff --binary "$release" > "$here/virtax/${release#v}.patch"
    for file in "${files[@]}"; do cp "$source/${file#*=}" "$here/virtax/${file%%=*}"; done
done
trees=$(mktemp -d)
trap 'rm -rf "$trees"' EXIT
for patch in "$here"/virtax/*.patch; do
    tree=$trees/$(basename "$patch")
    git init -q "$tree"
    git -C "$tree" config core.autocrlf false
    git -C "$tree" apply "${files[@]/#*=/--include=}" "$patch"
    for file in "${files[@]}"; do cmp "$here/virtax/${file%%=*}" "$tree/${file#*=}"; done
    echo "$(basename "$patch") adds what is in virtax/"
done
