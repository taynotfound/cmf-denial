#!/bin/bash
# Give Android apps Vulkan: PanVK built for Android (tools/build-android-panvk.sh) takes the place
# of the vendor image's vulkan.freedreno.so, the HAL Android loads for ro.hardware.vulkan=freedreno,
# which finds no GPU on this phone. Droidloom's file overrides (/etc/droidloom/cell.json) must
# replace a path that exists, so the file keeps the freedreno name. Droidloom restarts (Android apps
# close). Run again after a Droidloom update rewrites cell.json.
# usage: tools/install-android-vulkan.sh [root@10.77.71.2]
set -euo pipefail
TOP=$(cd "$(dirname "$0")/.." && pwd)
HOST=${1:-root@10.77.71.2}
SO=$TOP/out/android-panvk/vulkan.panfrost.so
SSH=(ssh -i "$TOP/vault/keys/tetris_ed25519" -o BatchMode=yes "$HOST")
SCP=(scp -q -i "$TOP/vault/keys/tetris_ed25519" -o BatchMode=yes)

[ -f "$SO" ] || "$TOP/tools/build-android-panvk.sh"
"${SCP[@]}" "$SO" "$HOST:/tmp/vulkan.panfrost.so"
"${SSH[@]}" sh -s <<'PHONE'
set -e
D=/usr/local/lib/tetris/droidloom-vulkan
install -d -m 755 $D
install -m 644 /tmp/vulkan.panfrost.so $D/
rm -f /tmp/vulkan.panfrost.so
cp /etc/droidloom/cell.json /etc/droidloom/cell.json.before-vulkan
python3 -I - <<'PY'
import json, os
p = "/etc/droidloom/cell.json"
c = json.load(open(p))
o = {"source": "/usr/local/lib/tetris/droidloom-vulkan/vulkan.panfrost.so",
     "target": "/vendor/lib64/hw/vulkan.freedreno.so"}
if o not in c["android_file_overrides"]:
    c["android_file_overrides"].append(o)
    open(p + ".tmp", "w").write(json.dumps(c, indent=2) + "\n")
    os.replace(p + ".tmp", p)
PY
U="runuser -u tay -- env HOME=/home/tay XDG_RUNTIME_DIR=/run/user/1000 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus"
# Droidloom checks cell.json only when it starts: put the old one back if it will not.
if ! $U droidloomctl restart || ! $U droidloomctl wait; then
    cp /etc/droidloom/cell.json.before-vulkan /etc/droidloom/cell.json
    $U systemctl --user reset-failed droidloom.service
    $U droidloomctl start
    echo "Droidloom refused the override; cell.json restored" >&2
    exit 1
fi
PHONE
