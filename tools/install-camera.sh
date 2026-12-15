#!/bin/bash
# Build Denial's Camera with this phone's patch (devices/tetris/apps/camera-qr.patch: QR codes in the preview) and
# install it as /usr/local/bin/denial-camera, which the Camera launcher entry then starts.
# Built in denial-apps' own workspace, where Camera is a member.
# usage: tools/install-camera.sh [root@10.77.71.2]
set -euo pipefail
TOP=$(cd "$(dirname "$0")/.." && pwd)
HOST=${1:-root@10.77.71.2}
OUT=$TOP/out
SYSROOT=$OUT/rust/phone
APPS=$OUT/apps/denial-apps

git -C "$APPS" checkout -q -- apps/camera
git -C "$APPS" apply "$TOP/devices/tetris/apps/camera-qr.patch"
# The other install scripts leave their copy of the Settings workspace files in out/apps, where Cargo, looking
# for braun's workspace, would take it for a broken one: they put it back on each run, so it can go.
rm -f "$OUT/apps/Cargo.toml" "$OUT/apps/Cargo.lock"
# Their apps, copied into apps/ for their own builds, would join this workspace.
git -C "$APPS" clean -qfd -- apps ':!apps/settings'

export PKG_CONFIG_ALLOW_CROSS=1 PKG_CONFIG_SYSROOT_DIR=$SYSROOT
export PKG_CONFIG_LIBDIR=$SYSROOT/usr/lib/pkgconfig:$SYSROOT/usr/share/pkgconfig
export RUSTC=$OUT/rust/tc/bin/rustc
export CC_aarch64_unknown_linux_gnu=$OUT/rust/aarch64-cc CXX_aarch64_unknown_linux_gnu=$OUT/rust/aarch64-cc
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=$OUT/rust/aarch64-cc
export CARGO_TARGET_DIR=$OUT/apps-target
(cd "$APPS" && cargo build --release --target aarch64-unknown-linux-gnu -p camera)
BIN=$CARGO_TARGET_DIR/aarch64-unknown-linux-gnu/release/camera

# A QR code photo for the phone to read back: the scanner's check.
qrencode -s 8 -m 4 -o "$OUT/qr-check.png" "https://github.com/taynotfound/cmf-denial"
python3 -c "from PIL import Image; import sys; Image.open(sys.argv[1]).convert('RGB').save(sys.argv[2], quality=90)" \
    "$OUT/qr-check.png" "$OUT/qr-check.jpg"

KEY=(-i "$TOP/vault/keys/tetris_ed25519" -o BatchMode=yes)
scp -q "${KEY[@]}" "$BIN" "$OUT/qr-check.jpg" "$HOST:/tmp/"
ssh "${KEY[@]}" "$HOST" sh -s <<'PHONE'
set -e
test "$(/tmp/camera --scan /tmp/qr-check.jpg)" = https://github.com/taynotfound/cmf-denial
install -m755 /tmp/camera /usr/local/bin/denial-camera
sed 's|^Exec=.*|Exec=/usr/local/bin/denial-camera|' /usr/share/applications/org.denialwm.Camera.desktop \
    > /usr/local/share/applications/org.denialwm.Camera.desktop
rm -f /tmp/camera /tmp/qr-check.jpg
PHONE
echo "camera installed"
