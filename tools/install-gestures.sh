#!/bin/bash
# Put the motion gestures (devices/tetris/gestures) on the phone as a user service of the session user; Settings →
# Gestures (CMF) switches them (the page comes with tetris_lock.dart, tools/install-keyboard.sh).
# usage: tools/install-gestures.sh [root@10.77.71.2]
set -euo pipefail
TOP=$(cd "$(dirname "$0")/.." && pwd)
HOST=${1:-root@10.77.71.2}
python3 -I "$TOP/devices/tetris/gestures/tetris-gestures.py" --selftest >/dev/null
scp -q -i "$TOP/vault/keys/tetris_ed25519" -o BatchMode=yes "$TOP/devices/tetris/gestures/tetris-gestures.py" \
    "$TOP/devices/tetris/rootfs/etc/systemd/user/tetris-gestures.service" "$HOST:/tmp/"
ssh -i "$TOP/vault/keys/tetris_ed25519" -o BatchMode=yes "$HOST" sh -s <<'PHONE'
set -e
install -Dm755 /tmp/tetris-gestures.py -t /usr/local/lib/tetris-gestures/
install -Dm644 /tmp/tetris-gestures.service -t /etc/systemd/user/
systemctl --global enable -q tetris-gestures.service
U="runuser -u tay -- env XDG_RUNTIME_DIR=/run/user/1000 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus"
$U systemctl --user daemon-reload
$U systemctl --user restart tetris-gestures.service
PHONE
echo "gestures installed"
