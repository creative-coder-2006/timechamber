#!/bin/bash
# Puts the programs with Timechamber in the place of virtax's own, or puts virtax's own back.
#   sudo tools/install.sh [FOLDER]      FOLDER is build/ after tools/build.sh, or where a download was unpacked
#   sudo tools/install.sh undo
# Of virtax's programs four are replaced: the machine monitor, the worker and the control plane, which are started again,
# and vx. If there is only a monitor in FOLDER, only the monitor is replaced, and timechamber.py controls time without vx.
# Machines that already run are left alone: they keep the monitor they were started with. Those started from now on get
# the new one. For use on a server of your own where you try things out, not where others rely on it.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
place=/usr/local/bin
[ "$(id -u)" = 0 ] || { echo "needs sudo" >&2; exit 1; }
[ -x "$place/virtax-vmm" ] || { echo "there is no virtax worker on this server: $place/virtax-vmm is missing" >&2; exit 1; }

changed=()
if [ "${1:-}" = undo ]; then
    for program in virtax-vmm virtax-worker virtax-control vx; do
        if [ -e "$place/$program.virtax" ]; then
            mv -f "$place/$program.virtax" "$place/$program"
        elif [ -e "$place/$program.timechamber" ]; then
            # There was none here before: virtax does not put vx in this place.
            rm -f "$place/$program" "$place/$program.timechamber"
        else
            continue
        fi
        changed+=("$program")
    done
    [ ${#changed[@]} -gt 0 ] || { echo "Timechamber is not installed here" >&2; exit 1; }
else
    from=${1:-$here/build}
    [ -x "$from/virtax-vmm" ] || { echo "there is no monitor in $from: tools/build.sh makes one, or take the download" >&2; exit 1; }
    has=$(grep -oE '[0-9]+\.[0-9]+\.[0-9]+' /var/lib/virtax/installed-server-version-worker | head -1)
    brings=$(cat "$from/VERSION")
    [ "$has" = "$brings" ] || { echo "this server runs virtax $has, and $from is for virtax $brings" >&2; exit 1; }
    for program in virtax-vmm virtax-worker virtax-control vx; do
        [ -x "$from/$program" ] || continue
        # A server that is no control node has no control plane. vx may live elsewhere: here it is found first.
        [ -e "$place/$program" ] || [ "$program" = vx ] || continue
        if [ -e "$place/$program" ] && [ ! -e "$place/$program.timechamber" ]; then
            [ -e "$place/$program.virtax" ] || cp -p "$place/$program" "$place/$program.virtax"
        elif [ ! -e "$place/$program" ]; then
            touch "$place/$program.timechamber"
        fi
        install -m 755 "$from/$program" "$place/$program.new"
        mv -f "$place/$program.new" "$place/$program"
        changed+=("$program")
    done
fi

# virtax keeps a monitor ready for its next machine. One that was started before has no machine yet, and is replaced.
for pid in $(pgrep -x virtax-vmm || true); do
    if [ "$(readlink "/proc/$pid/exe")" != "$place/virtax-vmm" ] && ! ls -l "/proc/$pid/fd" | grep -q 'virtax-memory'; then
        kill "$pid"
    fi
done
for program in virtax-control virtax-worker; do
    if [[ " ${changed[*]} " = *" $program "* ]]; then systemctl restart "$program"; fi
done
if [ "${1:-}" = undo ]; then echo "virtax's own programs are back: ${changed[*]}"; else echo "machines started from now on have Timechamber: ${changed[*]}"; fi
if [[ " ${changed[*]} " = *" vx "* ]]; then echo "a shell that used vx before looks for it anew after: hash -r"; fi
