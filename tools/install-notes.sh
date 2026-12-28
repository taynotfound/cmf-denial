#!/bin/bash
# Build Notes (devices/tetris/notes/app) for the phone and install it.
# The app is built inside denial-apps' Settings workspace (out/apps, see tools/build-apps.sh) as apps/notes, so
# it reuses the GPUI already compiled there; the workspace files are put back afterwards.
# usage: tools/install-notes.sh [root@10.77.71.2]
set -euo pipefail
TOP=$(cd "$(dirname "$0")/.." && pwd)
HOST=${1:-root@10.77.71.2}
OUT=$TOP/out
SYSROOT=$OUT/rust/phone
WS=$OUT/apps/denial-apps/apps/settings
SRC=$TOP/devices/tetris/notes

rm -rf "$OUT/apps/denial-apps/apps/notes"
cp -r "$SRC/app" "$OUT/apps/denial-apps/apps/notes"
cp "$WS/Cargo.toml" "$WS/Cargo.lock" "$OUT/apps/"
restore() { cp "$OUT/apps/Cargo.toml" "$OUT/apps/Cargo.lock" "$WS/"; }
trap restore EXIT
sed -i 's|^members = \[".",|members = [".", "../notes",|' "$WS/Cargo.toml"

export PKG_CONFIG_ALLOW_CROSS=1 PKG_CONFIG_SYSROOT_DIR=$SYSROOT
export PKG_CONFIG_LIBDIR=$SYSROOT/usr/lib/pkgconfig:$SYSROOT/usr/share/pkgconfig
export RUSTC=$OUT/rust/tc/bin/rustc
export CC_aarch64_unknown_linux_gnu=$OUT/rust/aarch64-cc CXX_aarch64_unknown_linux_gnu=$OUT/rust/aarch64-cc
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=$OUT/rust/aarch64-cc
export CARGO_TARGET_DIR=$OUT/apps-target
(cd "$WS" && cargo build --release --offline --target aarch64-unknown-linux-gnu -p tetris-notes)
BIN=$CARGO_TARGET_DIR/aarch64-unknown-linux-gnu/release/tetris-notes

KEY=(-i "$TOP/vault/keys/tetris_ed25519" -o BatchMode=yes)
scp -q "${KEY[@]}" "$BIN" "$SRC/app/tetris-notes.desktop" "$SRC/app/org.denialwm.Notes.png" "$HOST:/tmp/"
ssh "${KEY[@]}" "$HOST" sh -s <<'PHONE'
set -e
/tmp/tetris-notes --selftest
install -m755 /tmp/tetris-notes /usr/local/bin/tetris-notes
install -Dm644 /tmp/tetris-notes.desktop /usr/local/share/applications/tetris-notes.desktop
install -Dm644 /tmp/org.denialwm.Notes.png /usr/local/share/icons/hicolor/512x512/apps/org.denialwm.Notes.png
PHONE
echo "notes installed"
