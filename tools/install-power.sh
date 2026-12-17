#!/bin/bash
# Put the low power mode (devices/tetris/power) on the phone; Settings → Power (CMF) and the quick tile switch it
# (the page and tile come with tetris_lock.dart, tools/install-keyboard.sh).
# usage: tools/install-power.sh [root@10.77.71.2]
set -euo pipefail
TOP=$(cd "$(dirname "$0")/.." && pwd)
HOST=${1:-root@10.77.71.2}
SRC=$TOP/devices/tetris/power
python3 -I "$SRC/cmf-power.py" --selftest >/dev/null
scp -q -i "$TOP/vault/keys/tetris_ed25519" -o BatchMode=yes "$SRC"/*.py "$SRC"/*.service "$HOST:/tmp/"
ssh -i "$TOP/vault/keys/tetris_ed25519" -o BatchMode=yes "$HOST" sh -s <<'PHONE'
set -e
install -Dm755 /tmp/cmf-power.py /tmp/denial-ctl.py -t /usr/local/lib/cmf-power/
install -Dm644 /tmp/cmf-power.service /etc/systemd/system/cmf-power.service
systemctl daemon-reload
systemctl enable -q cmf-power.service
systemctl restart cmf-power.service
PHONE
echo "power installed"
