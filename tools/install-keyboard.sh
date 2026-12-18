#!/bin/bash
# Put our own keyboard (devices/tetris/keyboard) on the phone: copy the reference desktop from
# the plugin manager's snapshot of the kit, make it tetris_desktop with fork.py, select it in
# place of denial_desktop and let denial-plugins build it and switch the desktop to it (about
# 3 minutes; a failed build keeps the running desktop). Also sets German and English suggestions.
# Back to the stock desktop on the phone, as tay: denial-plugins undo (or off).
# usage: tools/install-keyboard.sh [root@10.77.71.2]
set -euo pipefail
TOP=$(cd "$(dirname "$0")/.." && pwd)
HOST=${1:-root@10.77.71.2}
SRC=$TOP/devices/tetris/keyboard
SSH=(ssh -i "$TOP/vault/keys/tetris_ed25519" -o BatchMode=yes "$HOST")
SCP=(scp -q -i "$TOP/vault/keys/tetris_ed25519" -o BatchMode=yes)

"${SSH[@]}" 'rm -rf /root/keyboard && mkdir -p /root/keyboard'
"${SCP[@]}" "$SRC/tetris_keyboard.dart" "$SRC/fork.py" "$TOP/devices/tetris/pad/tetris_pad_settings.dart" \
    "$TOP/devices/tetris/lock/tetris_lock.dart" \
    "$HOST:/root/keyboard/"
"${SSH[@]}" sh -s <<'PHONE'
set -e
H=/home/tay
P=$H/.local/share/tetris-keyboard/tetris_desktop
as_tay() { runuser -u tay -- env HOME=$H XDG_RUNTIME_DIR=/run/user/1000 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus "$@"; }
# The manager builds from its own snapshot of the kit: our copy must name the same packages.
as_tay denial-plugins prepare >/dev/null
K=$(ls -dt $H/.local/state/denial/plugins/build-kits/*/runtime | head -1)
# Denial 0.7.4/0.7.5 (issue denialwm/denial#451): the plugin manager wants gen/const_finder.dart.snapshot as a
# compiler cache input, but Flutter 3.50.3 dropped const_finder and the kit ships none. An empty file passes.
# shortcut: drop this once #451 is fixed upstream.
F=$(dirname $K)/engine/out/denial_linux_arm64_release/gen/const_finder.dart.snapshot
[ -e $F ] || as_tay sh -c "mkdir -p $(dirname $F) && touch $F"
rm -rf $P && mkdir -p $(dirname $P)
cp -r $K/plugins/denial_desktop $P
python3 -I /root/keyboard/fork.py $P $K /root/keyboard/tetris_keyboard.dart /root/keyboard/tetris_pad_settings.dart /root/keyboard/tetris_lock.dart
chown -R tay:tay $H/.local/share/tetris-keyboard

# Suggestions in German and English, and apps shrink above the keyboard instead of hiding under it
# (Settings > Keyboard > Resize apps above the keyboard). deniald reloads the file.
as_tay python3 - $H/.config/denial/settings.json <<'PY'
import json, os, sys
p = sys.argv[1]; d = json.load(open(p))
d.setdefault("osk", {})["predictionLanguages"] = ["de", "en"]
d["osk"]["resizeApps"] = True
# Home clock (CMF): the old Photo with depth switch became Wallpaper: Lock photo.
pl = d.setdefault("plugins", {})
if pl.get("tetris_home.photo") is True and "tetris_home.wallpaper" not in pl:
    pl["tetris_home.wallpaper"] = "lock"
t = p + ".tmp"; json.dump(d, open(t, "w"), indent=2); os.replace(t, p)
PY

as_tay denial-plugins remove denial_desktop >/dev/null 2>&1 || true
as_tay denial-plugins add $P
nice -n 10 runuser -u tay -- env HOME=$H XDG_RUNTIME_DIR=/run/user/1000 \
    DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus denial-plugins apply
PHONE
