#!/bin/bash
# Settings → Hotspot (CMF)'s root helper on the phone: dnsmasq (NetworkManager's DHCP and DNS for ipv4.method shared),
# the helper script and its socket. The page and tile come with the shell plugin (tools/install-keyboard.sh).
# usage: tools/install-hotspot.sh [root@10.77.71.2]
set -euo pipefail
TOP=$(cd "$(dirname "$0")/.." && pwd)
HOST=${1:-root@10.77.71.2}
R=$TOP/devices/tetris/rootfs
SSH=(ssh -i "$TOP/vault/keys/tetris_ed25519" -o BatchMode=yes "$HOST")
put() { "${SSH[@]}" "mkdir -p '$(dirname "$2")' && cat > '$2.new' && chmod $3 '$2.new' && mv '$2.new' '$2'" < "$1"; }
"${SSH[@]}" 'pacman -Q dnsmasq >/dev/null 2>&1 || pacman -S --noconfirm --needed dnsmasq'
put "$TOP/devices/tetris/hotspot/tetris-hotspot" /usr/local/lib/tetris-hotspot/tetris-hotspot 755
put "$R/etc/systemd/system/tetris-hotspot.socket" /etc/systemd/system/tetris-hotspot.socket 644
put "$R/etc/systemd/system/tetris-hotspot@.service" /etc/systemd/system/tetris-hotspot@.service 644
"${SSH[@]}" 'systemctl daemon-reload && systemctl enable --now tetris-hotspot.socket'
