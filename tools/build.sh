#!/bin/bash
# Builds virtax's machine monitor with Timechamber in it.  tools/build.sh [FOR_THE_SOURCE] [FOR_THE_RESULT] [test]
# VIRTAX=0.1.23 in front of it takes another release than the one in virtax/VERSION, if there is a patch for it.
# Needs git, curl, gcc, make, rustup's cargo, and the headers of the running kernel. Fetches virtax and Zig by itself.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
version=${VIRTAX:-$(cat "$here/virtax/VERSION")}
patch=$here/virtax/$version.patch
[ -e "$patch" ] || { echo "there is no patch for virtax $version" >&2; exit 1; }
source=${1:-$here/build/virtax-$version}
result=${2:-$here/build}
zig=0.17.1
zig_sum=3581863e3cbcfd0fce0efc682ce7e9e93da96668a977791d356a26d2a7e9b17a

mkdir -p "$result" "$(dirname "$source")"
result=$(cd "$result" && pwd)
if [ ! -d "$source/.git" ]; then
    git -c advice.detachedHead=false clone -q --depth 1 --branch "v$version" https://github.com/boxd-sh/virtax "$source"
fi
cd "$source"
[ "$(git describe --tags)" = "v$version" ] || { echo "$source is not virtax $version" >&2; exit 1; }
if ! git apply --reverse --check "$patch" 2>/dev/null; then
    git apply "$patch"
fi

if [ "$(zig version 2>/dev/null || true)" != "$zig" ]; then
    if [ ! -x "$result/zig/zig" ]; then
        curl -fsSL --retry 5 -o "$result/zig.tar.xz" "https://ziglang.org/download/$zig/zig-x86_64-linux-$zig.tar.xz" ||
            curl -fsSL --retry 5 -o "$result/zig.tar.xz" "https://pkg.hexops.org/zig/zig-x86_64-linux-$zig.tar.xz"
        echo "$zig_sum  $result/zig.tar.xz" | sha256sum --check --quiet
        mkdir -p "$result/zig"
        tar -xJf "$result/zig.tar.xz" -C "$result/zig" --strip-components=1
        rm "$result/zig.tar.xz"
    fi
    PATH=$result/zig:$PATH
fi

# virtax's own release build optimises the whole program at once. That takes much longer and changes nothing here, as
# tools/build of github.com/duongnq2798/later (Apache-2.0) says, from which these two settings are.
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 VIRTAX_RELEASE=$version
export CARGO_TARGET_DIR=$result/target
if [ "${3:-}" = test ]; then
    cargo test --release --locked --package virtax-vmm --lib -- leap wire
fi
cargo build --release --locked --package virtax-vmm
install -m 755 "$result/target/release/virtax-vmm" "$result/virtax-vmm"
echo "$version" > "$result/virtax-vmm.release"
echo "$result/virtax-vmm is virtax $version's monitor with Timechamber"
