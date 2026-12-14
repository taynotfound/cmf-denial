#!/bin/bash
# Build the Android text selection toolbar (devices/tetris/apps/selection-toolbar) and put it
# in Droidloom: the app through droidloomctl, the framework overlay as a preinstalled product
# overlay, then a Droidloom restart, since the framework reads the toolbar's component once at
# boot. Android drops shell-made overlays at boot, and Droidloom's file overrides
# (/etc/droidloom/cell.json) must replace a path that exists under /system, /system_ext, /product
# or /vendor; the overlay takes the place of the waterfall cutout emulation (a developer option).
# Run again after a Droidloom update rewrites cell.json.
# usage: tools/install-selection-toolbar.sh [root@10.77.71.2]
set -euo pipefail
TOP=$(cd "$(dirname "$0")/.." && pwd)
HOST=${1:-root@10.77.71.2}
OUT=$TOP/out/selection-toolbar
SSH=(ssh -i "$TOP/vault/keys/tetris_ed25519" -o BatchMode=yes "$HOST")
SCP=(scp -q -i "$TOP/vault/keys/tetris_ed25519" -o BatchMode=yes)

"$TOP/devices/tetris/apps/selection-toolbar/build.sh" "$OUT" >/dev/null 2>&1
"${SCP[@]}" "$OUT/selection-toolbar.apk" "$OUT/TetrisSelectionToolbarOverlay.apk" "$HOST:/tmp/"
"${SSH[@]}" sh -s <<'PHONE'
set -e
OV=/usr/local/lib/tetris/droidloom-overlay
install -d -m 755 $OV
install -m 644 /tmp/TetrisSelectionToolbarOverlay.apk $OV/
cp /etc/droidloom/cell.json /etc/droidloom/cell.json.before-toolbar
python3 -I - <<'PY'
import json, os
p = "/etc/droidloom/cell.json"
c = json.load(open(p))
o = {"source": "/usr/local/lib/tetris/droidloom-overlay",
     "target": "/product/overlay/DisplayCutoutEmulationWaterfall"}
if o not in c["android_file_overrides"]:
    c["android_file_overrides"].append(o)
    open(p + ".tmp", "w").write(json.dumps(c, indent=2) + "\n")
    os.replace(p + ".tmp", p)
PY
U="runuser -u tay -- env HOME=/home/tay XDG_RUNTIME_DIR=/run/user/1000 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus"
install -m 644 -o tay /tmp/selection-toolbar.apk /tmp/selection-toolbar-tay.apk
$U droidloomctl install /tmp/selection-toolbar-tay.apk
rm -f /tmp/selection-toolbar.apk /tmp/selection-toolbar-tay.apk /tmp/TetrisSelectionToolbarOverlay.apk
# The render service base class is hidden API (blocked for apps): exempt the toolbar's two
# framework packages, and nothing else, for every app process.
sp=$(pgrep -x system_server | head -1)
nsenter -t "$sp" -a /system/bin/sh -c 'PATH=/system/bin
    X="Landroid/service/selectiontoolbar/,Landroid/view/selectiontoolbar/"
    old=$(settings get global hidden_api_blacklist_exemptions)
    case "$old" in null|"") new=$X ;; *"$X"*) new=$old ;; *) new="$old,$X" ;; esac
    settings put global hidden_api_blacklist_exemptions "$new"'
# Droidloom checks cell.json only when it starts: put the old one back if it will not.
if ! $U droidloomctl restart || ! $U droidloomctl wait; then
    cp /etc/droidloom/cell.json.before-toolbar /etc/droidloom/cell.json
    $U systemctl --user reset-failed droidloom.service
    $U droidloomctl start
    echo "Droidloom refused the overlay; cell.json restored" >&2
    exit 1
fi
PHONE
