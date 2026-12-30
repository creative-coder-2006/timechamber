#!/bin/bash
# virtax's own tests of its Python and its TypeScript client, with the change in.  prove/clients.sh BUILD
# What fails without the change as well is none of ours. Needs uv, bun, and virtax's source in BUILD: tools/build.sh source.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
build=$(cd "${1:-$here/build}" && pwd)
version=$(cat "$here/virtax/VERSION")
source=$build/virtax-$version

typescript() { # SOURCE LOG: how it went, and what failed
    (cd "$1/sdk/typescript" && bun install --frozen-lockfile > /dev/null 2>&1 && bun test) > "$2" 2>&1 || true
    grep -qE '^ *[0-9]+ pass$' "$2" || { tail -n 30 "$2" >&2; exit 1; }
    grep -oP '^\(fail\) \K.*(?= \[[\d.]+ms\]$)' "$2" | sort -u || true
}
failed=$(typescript "$source" "$build/typescript.log")
echo "the TypeScript client: $(grep -oP '^ *\K\d+(?= pass$)' "$build/typescript.log") passed, $(grep -oP '^ *\K\d+(?= fail$)' "$build/typescript.log") failed"
if [ -n "$failed" ]; then
    git -C "$source" worktree add --force --detach "$build/plain" "v$version" > /dev/null 2>&1
    before=$(typescript "$build/plain" "$build/plain.log")
    git -C "$source" worktree remove --force "$build/plain"
    echo "Failing in virtax as it is, too: $(comm -12 <(echo "$failed") <(echo "$before"))"
    ours=$(comm -23 <(echo "$failed") <(echo "$before"))
    [ -z "$ours" ] || { echo "Failing only with the change: $ours"; exit 1; }
fi

export UV_PROJECT_ENVIRONMENT=$build/python
cd "$source/sdk/python"
./generate > /dev/null 2>&1
uv run --quiet --frozen --group dev python -m pytest -q > "$build/python.log" 2>&1 || { tail -n 60 "$build/python.log"; exit 1; }
echo "the Python client: $(grep -oP '^\d+ passed' "$build/python.log")"
