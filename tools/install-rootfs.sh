#!/bin/bash
# Copy devices/tetris/rootfs/ onto the running phone (phonewave's layout: each
# file installs at the same path), with the ringtones and touch sounds made by
# devices/tetris/sounds/make-sounds.py, then reload systemd.
# usage: tools/install-rootfs.sh [root@10.77.71.2]
set -euo pipefail
TOP=$(cd "$(dirname "$0")/.." && pwd)
HOST=${1:-root@10.77.71.2}
SSH=(ssh -i "$TOP/vault/keys/tetris_ed25519" -o StrictHostKeyChecking=accept-new "$HOST")
STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT
cp -a "$TOP/devices/tetris/rootfs/." "$STAGE/"
python3 -I "$TOP/devices/tetris/sounds/make-sounds.py" "$STAGE/usr/share/sounds/denial-phone"
tar -C "$STAGE" --owner=0 --group=0 -cf - . | "${SSH[@]}" 'tar -xf - -C / --no-same-owner --keep-directory-symlink && systemctl daemon-reload'
