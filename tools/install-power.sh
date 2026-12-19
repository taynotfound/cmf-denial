#!/bin/bash
# Put the low power mode (devices/tetris/power) on the phone; Settings → Power (CMF) and the quick tile switch it
# (the page and tile come with tetris_lock.dart, tools/install-keyboard.sh).
# tetris-offcharge.service: a power-off on the charger boots LK's charger mode (no modem); keep that boot dark.
# tetris-sleeptest.service: the battery sleep test (stop and disable it once the GPU wake reset is understood).
# usage: tools/install-power.sh [root@10.77.71.2]
set -euo pipefail
TOP=$(cd "$(dirname "$0")/.." && pwd)
HOST=${1:-root@10.77.71.2}
SRC=$TOP/devices/tetris/power
python3 -I "$SRC/cmf-power.py" --selftest >/dev/null
python3 -I "$SRC/tetris-sleeptest.py" --selftest >/dev/null
python3 -I "$SRC/tetris-offcharge.py" --selftest >/dev/null
scp -q -i "$TOP/vault/keys/tetris_ed25519" -o BatchMode=yes "$SRC"/*.py "$SRC"/*.service "$HOST:/tmp/"
ssh -i "$TOP/vault/keys/tetris_ed25519" -o BatchMode=yes "$HOST" sh -s <<'PHONE'
set -e
install -Dm755 /tmp/cmf-power.py /tmp/denial-ctl.py /tmp/tetris-sleeptest.py /tmp/tetris-offcharge.py -t /usr/local/lib/cmf-power/
install -Dm644 /tmp/cmf-power.service /tmp/tetris-sleeptest.service /tmp/tetris-offcharge.service -t /etc/systemd/system/
systemctl daemon-reload
systemctl enable -q cmf-power.service tetris-sleeptest.service tetris-offcharge.service
systemctl restart cmf-power.service tetris-sleeptest.service
PHONE
echo "power installed"
