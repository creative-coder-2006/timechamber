#!/bin/bash
# Makes the package of virtax's Python client with Timechamber in it.  tools/client.sh [BUILD]
# It is virtax's own, and has two calls more: client.machine.skip and client.machine.skipping. Needs uv, and virtax's source
# with the change in it, which tools/build.sh leaves in BUILD.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
result=$(cd "${1:-$here/build}" && pwd)
version=$(cat "$here/virtax/VERSION")
source=$result/virtax-$version/sdk/python
export UV_PROJECT_ENVIRONMENT=$result/python
(cd "$source" && ./generate > /dev/null)
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
cp -r "$source/src" "$source/README.md" "$source/LICENSE" "$source/pyproject.toml" "$stage/"
find "$stage" -name __pycache__ -prune -exec rm -rf {} +
printf '__version__ = "%s+timechamber"\n' "$version" > "$stage/src/virtax/_version.py"
rm -f "$result"/virtax-*.whl
(cd "$stage" && SOURCE_DATE_EPOCH=$(date -d 2026-12-30 +%s) uv build --quiet --wheel --out-dir "$result")
ls "$result"/virtax-*.whl
