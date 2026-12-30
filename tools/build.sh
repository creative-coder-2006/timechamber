#!/bin/bash
# Builds virtax with Timechamber in it.  tools/build.sh [source|monitor|all] [FOR_THE_RESULT] [test]
# "monitor" builds virtax's machine monitor alone, which is enough for timechamber.py: a minute or two. "all", which is
# what you get if you say nothing, builds the worker, the control plane and vx as well, for `vx machine skip`. "source" only
# puts virtax's source there, with the change in it.
# For the release of virtax that runs on this server, or the one in virtax/VERSION if none does. VIRTAX=0.1.27 in front of it
# takes that one.
# Needs git, curl, gcc, make, rustup's cargo, and the headers of the running kernel. Fetches virtax, Zig and, for the
# worker, Go and bpf-linker by itself, in the versions and by the checksums that virtax's own ./setup names.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
runs=$(grep -oE '[0-9]+\.[0-9]+\.[0-9]+' /var/lib/virtax/installed-server-version-worker 2> /dev/null | head -1 || true)
version=${VIRTAX:-${runs:-$(cat "$here/virtax/VERSION")}}
patch=$here/virtax/$version.patch
[ -e "$patch" ] || { echo "there is no Timechamber for virtax $version: only for $(cd "$here/virtax" && ls ./*.patch | sed 's/^..//; s/.patch$//' | paste -sd ' ')" >&2; exit 1; }
what=${1:-all}
result=${2:-$here/build}
mkdir -p "$result"
result=$(cd "$result" && pwd)
source=$result/virtax-$version
kit=$result/kit

if [ ! -d "$source/.git" ]; then
    git -c advice.detachedHead=false clone -q --depth 1 --branch "v$version" https://github.com/boxd-sh/virtax "$source"
fi
cd "$source"
[ "$(git describe --tags)" = "v$version" ] || { echo "$source is not virtax $version" >&2; exit 1; }
# Only files that differ are touched, so that only they are built again.
if ! git apply --reverse --check "$patch" 2>/dev/null; then
    git stash -q --include-untracked 2>/dev/null || true
    git apply "$patch"
fi
[ "$what" != source ] || { echo "$source"; exit; }

pin() { sed -n "s/^ *$1=//p" setup | head -1; }
fetch() { # NAME SUM URL...: a file, once, if it is what it should be
    [ -e "$kit/$1" ] && return
    mkdir -p "$kit"
    local name=$1 sum=$2 url
    shift 2
    for url in "$@"; do
        if curl -fsSL --retry 5 -o "$kit/$name.new" "$url" && echo "$sum  $kit/$name.new" | sha256sum --check --quiet; then
            mv "$kit/$name.new" "$kit/$name"
            return
        fi
    done
    echo "$name cannot be fetched" >&2
    exit 1
}

zig=$(pin zig_version)
if [ "$(zig version 2>/dev/null || true)" != "$zig" ]; then
    archive=zig-x86_64-linux-$zig.tar.xz
    fetch zig.tar.xz "$(pin zig_sha256)" "https://ziglang.org/download/$zig/$archive" "https://pkg.hexops.org/zig/$archive"
    [ -x "$kit/zig/zig" ] || { mkdir -p "$kit/zig"; tar -xJf "$kit/zig.tar.xz" -C "$kit/zig" --strip-components=1; }
    PATH=$kit/zig:$PATH
fi
packages=(--package virtax-vmm)
programs=(virtax-vmm)
if [ "$what" = all ]; then
    go=$(pin go_version)
    linker=$(pin bpf_linker_version)
    fetch go.tar.gz "$(pin go_sha256)" "https://go.dev/dl/go$go.linux-amd64.tar.gz"
    [ -x "$kit/go/bin/go" ] || tar -xzf "$kit/go.tar.gz" -C "$kit"
    fetch bpf-linker.tar.zst "$(pin bpf_linker_sha256)" "https://github.com/aya-rs/bpf-linker/releases/download/v$linker/bpf-linker-x86_64-unknown-linux-musl.tar.zst"
    [ -x "$kit/bin/bpf-linker" ] || { mkdir -p "$kit/bin"; zstd -dcq "$kit/bpf-linker.tar.zst" | tar -xf - -C "$kit/bin"; }
    PATH=$kit/bin:$kit/go/bin:$PATH
    rustup toolchain install "$(sed -n 's/^channel *= *"\(.*\)"/\1/p' worker/ebpf/rust-toolchain.toml)" --profile minimal --component rust-src > /dev/null 2>&1
    (cd worker/images && GOTOOLCHAIN=local go mod download)
    packages+=(--package virtax-worker --package virtax-control --package virtax-cli)
    programs+=(virtax-worker virtax-control vx)
fi

# virtax's own release build optimises the whole program at once. That takes much longer and changes nothing here, as
# tools/build of github.com/duongnq2798/later (Apache-2.0) says, from which these two settings are.
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 VIRTAX_RELEASE=$version
export CARGO_TARGET_DIR=$result/target
if [ "${3:-}" = test ]; then
    cargo test --release --locked --package virtax-vmm --lib -- vm::leap vm::talk vm::group vm::clocks vm::virtio::vsock
    if [ "$what" = all ]; then
        cargo test --release --locked --package virtax-worker -- skip
        cargo test --release --locked --package virtax-cli -- skip
    fi
fi
cargo build --release --locked "${packages[@]}"
for program in "${programs[@]}"; do
    install -m 755 "$result/target/release/$program" "$result/$program"
done
echo "$version" > "$result/VERSION"
echo "in $result, for virtax $version: ${programs[*]}"
