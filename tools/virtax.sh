#!/bin/bash
# Installs virtax, in the release that Timechamber is made for, on this one server, to try things out. For an empty Ubuntu
# with KVM, a kernel of 6.17 or later, and sudo without a password.  tools/virtax.sh [FOLDER]
# VIRTAX=0.1.27 in front of it takes another release than the one in virtax/VERSION.
# Then:  . FOLDER/env
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
version=${VIRTAX:-$(cat "$here/virtax/VERSION")}
lab=${1:-$HOME/virtax}
releases=https://storage.googleapis.com/virtax-releases
mkdir -p "$lab"

sudo apt-get update -qq
sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -qq openssh-server "linux-headers-$(uname -r)" dkms jq curl > /dev/null

# virtax's installer reaches every server over ssh, this one too.
mkdir -p ~/.ssh && chmod 700 ~/.ssh
[ -f ~/.ssh/id_ed25519 ] || ssh-keygen -q -t ed25519 -N '' -f ~/.ssh/id_ed25519
touch ~/.ssh/authorized_keys && chmod 600 ~/.ssh/authorized_keys
grep -qF "$(cat ~/.ssh/id_ed25519.pub)" ~/.ssh/authorized_keys || cat ~/.ssh/id_ed25519.pub >> ~/.ssh/authorized_keys
route=$(ip -4 route get 1.1.1.1)
at=$(grep -oP 'src \K\S+' <<< "$route")
card=$(grep -oP 'dev \K\S+' <<< "$route")
# Some hosts, boxd's among them, bring an ssh of their own and lock the usual one away. Then one that takes keys only, and
# listens on this server's own address only, does. systemd starts it, so that whoever comes in sees the same mounts as the
# server's services do.
sudo systemctl start ssh 2> /dev/null || systemctl is-active --quiet ssh-for-virtax || {
    sudo mkdir -p /run/sshd
    sudo systemd-run --quiet --collect --unit=ssh-for-virtax /usr/sbin/sshd -D -o "ListenAddress=$at" \
        -o PasswordAuthentication=no -o KbdInteractiveAuthentication=no
}
for _ in $(seq 20); do ssh-keyscan -H "$at" >> ~/.ssh/known_hosts 2> /dev/null && break; sleep 0.5; done
ssh -o BatchMode=yes "$USER@$at" sudo -n true || { echo "this server cannot be reached from itself with ssh and sudo" >&2; exit 1; }

cat > "$lab/cluster.toml" <<TOML
[release]
url = "$releases"
version = "$version"

[cluster]
ssh = "$USER@$at"
at = "$at"
name_servers = ["1.1.1.1", "8.8.8.8"]

[[cluster.ranges]]
name = "ports"
use = "ports"
blocks = ["$at/32"]
only = [{ from = 30000, to = 32767 }]

[[cluster.ranges]]
name = "hosts"
use = "hosts"
blocks = ["$at/32"]

[cluster.worker]
outside = "$card"

[[control]]
name = "ctl-0"

[[worker]]
name = "worker-0"

[worker.storage.pools.local]
file = "/var/lib/virtax-pool.img"
size = "${POOL:-24GiB}"

[[ingress]]
name = "ingress-0"
addresses = ["$at"]
TOML

export VIRTAX_VERSION=$version VIRTAX_INSTALL_DIR=$lab
curl -fsSL --retry 3 "$releases/install-virtax-install.sh" | sh
curl -fsSL --retry 3 "$releases/install-vx.sh" | sh
cd "$lab"
./virtax-install up cluster.toml
echo "export VIRTAX_API=$at VIRTAX_API_KEY=$(cat .virtax-state/api-key) PATH=\$PATH:$lab" > env
chmod 600 env
echo "virtax $version runs here. Next:  . $lab/env"
