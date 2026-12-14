#!/bin/bash
# Tell Android the truth about the GPU: OpenGL ES 3.1. Droidloom declares ES 3.2 and the Android
# extension pack for every phone (ro.opengles.version=196610, android.hardware.opengles.aep), but
# panfrost gives this Mali-G615 ES 3.1 only (no geometry or tessellation shaders), so an app that
# believes the declaration and asks for a 3.2 context gets EGL_BAD_MATCH. Through Droidloom's file
# overrides (/etc/droidloom/cell.json) Android gets copies of its vendor build.prop and feature
# list with 196609 and without the extension pack, then Droidloom restarts (Android apps close).
# Run again after a Droidloom update rewrites cell.json or the files.
# usage: tools/install-android-gles.sh [root@10.77.71.2]
set -euo pipefail
TOP=$(cd "$(dirname "$0")/.." && pwd)
HOST=${1:-root@10.77.71.2}
SSH=(ssh -i "$TOP/vault/keys/tetris_ed25519" -o BatchMode=yes "$HOST")

"${SSH[@]}" sh -s <<'PHONE'
set -e
D=/usr/local/lib/tetris/droidloom-gles
install -d -m 755 $D
cp /etc/droidloom/cell.json /etc/droidloom/cell.json.before-gles
python3 -I - <<'PY'
import json, os, re, subprocess
D = "/usr/local/lib/tetris/droidloom-gles"
PROP = "/vendor/build.prop"
FEATURES = "/vendor/etc/permissions/android.hardware.droidloom_app_compatibility.xml"
p = "/etc/droidloom/cell.json"
c = json.load(open(p))
over = c["android_file_overrides"]

# build.prop: Droidloom's own override, with the version Mesa really gives.
entry = next(o for o in over if o["target"] == PROP)
src = entry["source"]
if src.startswith(D):
    src = "/usr/lib/droidloom/current/overrides/vendor/build.prop"
s = open(src).read()
assert s.count("ro.opengles.version=196610\n") == 1, "ro.opengles.version changed: check " + src
open(f"{D}/build.prop", "w").write(s.replace("ro.opengles.version=196610\n", "ro.opengles.version=196609\n"))
entry["source"] = f"{D}/build.prop"

# The feature list, from the vendor image, without the extension pack.
x = subprocess.run(["debugfs", "-R", "cat " + FEATURES.removeprefix("/vendor"), c["vendor_image"]],
                   capture_output=True, text=True, check=True).stdout
aep = r'\n *<!-- The product declares OpenGL ES 3\.2 \(ro\.opengles\.version\)\. -->\n *<feature name="android\.hardware\.opengles\.aep" />'
assert len(re.findall(aep, x)) == 1, "extension pack line changed: check " + FEATURES
open(f"{D}/features.xml", "w").write(re.sub(aep, "", x))
o = {"source": f"{D}/features.xml", "target": FEATURES}
if o not in over:
    over.append(o)
open(p + ".tmp", "w").write(json.dumps(c, indent=2) + "\n")
os.replace(p + ".tmp", p)
PY
chmod 644 $D/*
U="runuser -u tay -- env HOME=/home/tay XDG_RUNTIME_DIR=/run/user/1000 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus"
# Droidloom checks cell.json only when it starts: put the old one back if it will not.
if ! $U droidloomctl restart || ! $U droidloomctl wait; then
    cp /etc/droidloom/cell.json.before-gles /etc/droidloom/cell.json
    $U systemctl --user reset-failed droidloom.service
    $U droidloomctl start
    echo "Droidloom refused the overrides; cell.json restored" >&2
    exit 1
fi
sp=$(pgrep -x system_server | head -1)
nsenter -t "$sp" -a /system/bin/sh -c 'PATH=/system/bin; getprop ro.opengles.version; pm list features | grep -c opengles.aep || true'
PHONE
