#!/bin/bash
# Puts the monitor with Timechamber in the place of virtax's own, or puts virtax's own back.
#   sudo tools/install.sh [build/virtax-vmm]
#   sudo tools/install.sh undo
# Machines that already run are left alone: they keep the monitor they were started with. Those started from now on get
# the new one. For use on a server of your own where you try things out, not where others rely on it.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
place=/usr/local/bin/virtax-vmm
kept=$place.virtax
[ "$(id -u)" = 0 ] || { echo "needs sudo" >&2; exit 1; }
[ -x "$place" ] || { echo "there is no virtax worker on this server: $place is missing" >&2; exit 1; }

if [ "${1:-}" = undo ]; then
    [ -e "$kept" ] || { echo "Timechamber is not installed here" >&2; exit 1; }
    mv -f "$kept" "$place"
else
    new=${1:-$here/build/virtax-vmm}
    wanted=$(cat "$here/virtax/VERSION")
    has=$("$place" --version 2>/dev/null | grep -oE '[0-9]+\.[0-9]+\.[0-9]+' | head -1 || true)
    [ -z "$has" ] || [ "$has" = "$wanted" ] || { echo "this server runs virtax $has, and Timechamber is made for $wanted" >&2; exit 1; }
    [ -e "$kept" ] || cp -p "$place" "$kept"
    install -m 755 "$new" "$place.new"
    mv -f "$place.new" "$place"
fi

# virtax keeps a monitor ready for its next machine. One that was started before has no machine yet, and is replaced.
for pid in $(pgrep -x virtax-vmm); do
    if [ "$(readlink "/proc/$pid/exe")" != "$place" ] && ! ls -l "/proc/$pid/fd" | grep -q 'virtax-memory'; then
        kill "$pid"
    fi
done
if [ "${1:-}" = undo ]; then echo "virtax's own monitor is back"; else echo "machines started from now on have Timechamber"; fi
