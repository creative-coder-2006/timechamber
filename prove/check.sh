#!/bin/bash
# What virtax asks of whoever changes it: the steps of its own ./check that look at what Timechamber changes, with the change
# in.  prove/check.sh BUILD
# That is the format, and the lints with every warning an error: of everything on x86-64, of the changed programs on ARM, of vx
# on macOS and Windows, and of the Python and TypeScript clients with their types. The tests that belong to it run elsewhere:
# clients.sh, and the job "virtax" on GitHub. Needs virtax's source and the tools that tools/build.sh all leaves in BUILD,
# rustup, uv, bun, and gcc and g++ for aarch64-linux-gnu.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
build=$(cd "${1:-$here/build}" && pwd)
cd "$build/virtax-$(cat "$build/VERSION")"
export PATH=$build/kit/zig:$build/kit/bin:$build/kit/go/bin:$PATH CARGO_TARGET_DIR=$build/check
export CARGO_BUILD_WARNINGS=deny CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 UV_PROJECT_ENVIRONMENT=$build/python
export CC_aarch64_unknown_linux_gnu=aarch64-linux-gnu-gcc CXX_aarch64_unknown_linux_gnu=aarch64-linux-gnu-g++
export CC_aarch64_apple_darwin=$PWD/release/zig-macos-cc AR_aarch64_apple_darwin=$PWD/release/zig-macos-ar
export CC_x86_64_pc_windows_gnu=$PWD/release/zig-windows-cc AR_x86_64_pc_windows_gnu=$PWD/release/zig-windows-ar
rustup target add aarch64-unknown-linux-gnu > /dev/null 2>&1
# Some steps look at what git knows of, and the change was only laid over the files.
git add --intent-to-add .
changed=()
for package in virtax virtax-{vmm,worker,control,control-api,cli,client,machine,program,ingress}; do changed+=(--package "$package"); done

steps=0
right=0
step() { # NAME COMMAND...
    steps=$((steps + 1))
    if "${@:2}" > "$build/check.log" 2>&1; then
        right=$((right + 1))
        echo "right  $1" >&2
    else
        echo "WRONG  $1"
        tail -n 40 "$build/check.log" >&2
    fi
}
step "the format of all Rust" cargo fmt --all --check
step "what is under Apache 2.0 needs nothing of the core" release/open-all-the-way
# But for a module for the machines' kernel, which is built against the kernel that runs here, and not every one will do.
step "lints of everything on x86-64" cargo clippy --locked --workspace --exclude virtax-guest-module --all-targets
step "lints of what is changed, on ARM" cargo clippy --locked --target aarch64-unknown-linux-gnu --all-targets "${changed[@]}"
step "lints of vx on macOS" cargo clippy --locked --target aarch64-apple-darwin --package virtax-cli
step "lints of vx on Windows" cargo clippy --locked --target x86_64-pc-windows-gnu --package virtax-cli --all-targets
cd sdk/python
step "the Python client's generated parts" ./generate
step "its format" uv run --quiet --frozen ruff format --check src tests tools
step "its lints" uv run --quiet --frozen ruff check src tests tools
step "its types" uv run --quiet --frozen mypy
step "the API's own test of its files" ../../release/same-api-test
cd ../typescript
step "the TypeScript client's packages" bun install --frozen-lockfile
step "its lints and types" bun run check
step "what the packages of all clients carry" ../../release/published-files
echo "virtax's own checks: $right of $steps right"
[ "$right" = "$steps" ]
