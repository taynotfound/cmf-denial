#!/bin/bash
# Put the background tests (devices/tetris/tests) on the phone; Settings → Tests (CMF) switches them.
# usage: tools/install-tests.sh [root@10.77.71.2]
set -euo pipefail
TOP=$(cd "$(dirname "$0")/.." && pwd)
HOST=${1:-root@10.77.71.2}
SRC=$TOP/devices/tetris/tests
python3 -I "$SRC/gps-test.py" --selftest >/dev/null
scp -q -i "$TOP/vault/keys/tetris_ed25519" -o BatchMode=yes "$SRC"/*.py "$SRC"/*.path "$SRC"/*.service "$HOST:/tmp/"
ssh -i "$TOP/vault/keys/tetris_ed25519" -o BatchMode=yes "$HOST" sh -s <<'PHONE'
set -e
H=/home/tay; D=$H/.local/share/cmf-tests; U=$H/.config/systemd/user
mkdir -p $D $U
cp /tmp/gps-test.py /tmp/cmf-tests.py $D/
cp /tmp/cmf-tests.path /tmp/cmf-tests.service /tmp/cmf-gps-test.service $U/
chown -R tay:tay $D $U
runuser -u tay -- env XDG_RUNTIME_DIR=/run/user/1000 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus \
    sh -c 'systemctl --user daemon-reload && systemctl --user enable --now cmf-tests.path'
PHONE
echo "tests installed"
