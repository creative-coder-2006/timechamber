#!/bin/bash
# From an empty Ubuntu server to an hour skipped:
#   curl -fsSL https://github.com/creative-coder-2006/timechamber/releases/latest/download/try.sh | bash
# Installs virtax if it is not there yet, puts Timechamber's programs in the place of virtax's, starts a machine and has it
# sleep for an hour. For a server of your own to try things out on: x86-64 with KVM, Linux 6.17 or later, and sudo without
# a password. To take it off again: sudo tools/install.sh undo in the folder that this makes.
set -euo pipefail

# Bash reads what comes through a pipe line by line, and whatever it starts, such as virtax's installer, may read on in its
# place: the rest of this would be gone. So all of it is one function, which is read to its end before anything is done.
main() {
    from=${TIMECHAMBER_FROM:-https://github.com/creative-coder-2006/timechamber/releases/latest/download}
    [ "$(uname -m)" = x86_64 ] || { echo "Timechamber is for x86-64 only" >&2; exit 1; }
    [ -e /dev/kvm ] || { echo "this server has no KVM, and so cannot run virtax's machines" >&2; exit 1; }
    [ "$(printf '%s\n' 6.17 "$(uname -r)" | sort -V | head -1)" = 6.17 ] || { echo "virtax needs Linux 6.17 or later, and this is $(uname -r)" >&2; exit 1; }
    command -v zstd > /dev/null && command -v jq > /dev/null || { sudo apt-get update -qq; sudo apt-get install -y -qq zstd jq > /dev/null; }

    # For the release of virtax that runs here, if any does.
    curl -fsSL --retry 3 -O "$from/SHA256SUMS"
    runs=$(grep -oE '[0-9]+\.[0-9]+\.[0-9]+' /var/lib/virtax/installed-server-version-worker 2> /dev/null | head -1 || true)
    version=${runs:-0.1.26}
    name=timechamber-for-virtax-$version-x86_64
    grep -q " $name" SHA256SUMS || { echo "this server runs virtax $version, and there is Timechamber for $(grep -oP 'timechamber-for-virtax-\K[0-9.]+(?=-)' SHA256SUMS | paste -sd ' ')" >&2; exit 1; }
    curl -fsSL --retry 3 -O "$from/$name.tar.zst"
    sha256sum --check --quiet --ignore-missing SHA256SUMS
    tar --zstd -xf "$name.tar.zst"
    cd "$name"
    if [ ! -x /usr/local/bin/virtax-vmm ]; then
        echo "virtax is not here yet: installing virtax $version, which takes a few minutes"
        tools/virtax.sh > virtax.log 2>&1 || { tail -20 virtax.log >&2; exit 1; }
    fi
    [ ! -f ~/virtax/env ] || . ~/virtax/env
    sudo tools/install.sh "$PWD"
    for _ in $(seq 60); do vx machine list > /dev/null 2>&1 && break; sleep 1; done

    # Now and then a registry sends nothing for minutes. Then another one that has the same image is asked.
    disk=
    for registry in public.ecr.aws/docker mirror.gcr.io docker.io; do
        disk=$(vx disk from-image "$registry/library/alpine:3.22" --name demo --json | jq -r .id) || disk=
        [ -n "$disk" ] && timeout 90 vx disk wait "$disk" > /dev/null && break
        echo "nothing comes from $registry"
        vx disk remove "$disk" > /dev/null 2>&1 || true
        disk=
    done
    [ -n "$disk" ] || { echo "no registry sends the image alpine:3.22, which the machine is made from" >&2; exit 1; }
    net=$(vx network create --name demo --json | jq -r .id)
    machine=$(vx machine create "$disk" --name demo --cpus 1 --memory 256M --net "eth0=$net" --wait --json -- sleep 1000000000 | jq -r .id)
    echo
    echo "\$ vx machine skip $machine -- sh -c 'date; sleep 3600; date'"
    vx machine skip "$machine" -- sh -c 'date; sleep 3600; date'
    cat <<TEXT

A machine called demo runs now. Go on with:
  . ~/virtax/env
  vx machine skip $machine --for 1d      a day of its life
  vx machine skip --help
TEXT
}

main
