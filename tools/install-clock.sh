#!/bin/bash
# Build the Clock app (devices/tetris/clock/app) for the phone and install it with the alarm helper, its service
# and the alarm sounds.
# The app is built inside denial-apps' Settings workspace (out/apps, see tools/build-apps.sh) as apps/clock, so it
# reuses the GPUI already compiled there; the workspace files are put back afterwards.
# usage: tools/install-clock.sh [root@10.77.71.2]
set -euo pipefail
TOP=$(cd "$(dirname "$0")/.." && pwd)
HOST=${1:-root@10.77.71.2}
OUT=$TOP/out
SYSROOT=$OUT/rust/phone
WS=$OUT/apps/denial-apps/apps/settings
SRC=$TOP/devices/tetris/clock

python3 -I -c "import ast,sys; ast.parse(open(sys.argv[1]).read())" "$SRC/tetris-clock-helper.py"
rm -rf "$OUT/apps/denial-apps/apps/clock"
cp -r "$SRC/app" "$OUT/apps/denial-apps/apps/clock"
cp "$WS/Cargo.toml" "$WS/Cargo.lock" "$OUT/apps/"
restore() { cp "$OUT/apps/Cargo.toml" "$OUT/apps/Cargo.lock" "$WS/"; }
trap restore EXIT
sed -i 's|^members = \[".",|members = [".", "../clock",|' "$WS/Cargo.toml"

export PKG_CONFIG_ALLOW_CROSS=1 PKG_CONFIG_SYSROOT_DIR=$SYSROOT
export PKG_CONFIG_LIBDIR=$SYSROOT/usr/lib/pkgconfig:$SYSROOT/usr/share/pkgconfig
export RUSTC=$OUT/rust/tc/bin/rustc
export CC_aarch64_unknown_linux_gnu=$OUT/rust/aarch64-cc CXX_aarch64_unknown_linux_gnu=$OUT/rust/aarch64-cc
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=$OUT/rust/aarch64-cc
export CARGO_TARGET_DIR=$OUT/apps-target
(cd "$WS" && cargo build --release --offline --target aarch64-unknown-linux-gnu -p tetris-clock)
BIN=$CARGO_TARGET_DIR/aarch64-unknown-linux-gnu/release/tetris-clock

KEY=(-i "$TOP/vault/keys/tetris_ed25519" -o BatchMode=yes)
python3 -I "$TOP/devices/tetris/rice/sounds.py" "$OUT/clock-sounds" >/dev/null
scp -q "${KEY[@]}" "$BIN" "$SRC/app/tetris-clock.desktop" "$SRC/app/org.denialwm.Clock.png" "$SRC/tetris-clock-helper.py" "$SRC/tetris-clock.service" \
    "$HOST:/tmp/"
scp -q "${KEY[@]}" "$OUT"/clock-sounds/alarm-*.wav "$HOST:/home/tay/.local/share/tetris-rice/sounds/"
ssh "${KEY[@]}" "$HOST" sh -s <<'PHONE'
set -e
/tmp/tetris-clock --selftest
install -m755 /tmp/tetris-clock /usr/local/bin/tetris-clock
install -Dm644 /tmp/tetris-clock.desktop /usr/local/share/applications/tetris-clock.desktop
install -Dm644 /tmp/org.denialwm.Clock.png /usr/local/share/icons/hicolor/512x512/apps/org.denialwm.Clock.png
install -Dm644 /tmp/tetris-clock-helper.py /usr/local/lib/tetris/tetris-clock-helper.py
install -m644 /tmp/tetris-clock.service /etc/systemd/system/tetris-clock.service
chown -R tay:tay /home/tay/.local/share/tetris-rice/sounds
install -d -o tay -g tay /home/tay/Music/Alarms
systemctl daemon-reload
systemctl enable -q tetris-clock.service
systemctl restart tetris-clock.service
PHONE
echo "clock installed"
