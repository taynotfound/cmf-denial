#!/bin/bash
# Build tetris-location (devices/tetris/gps/location) for the phone and install it with its unit.
# usage: tools/install-location.sh [root@10.77.71.2]
set -euo pipefail
TOP=$(cd "$(dirname "$0")/.." && pwd)
HOST=${1:-root@10.77.71.2}
OUT=$TOP/out
export RUSTC=$OUT/rust/tc/bin/rustc
export CC_aarch64_unknown_linux_gnu=$OUT/rust/aarch64-cc
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=$OUT/rust/aarch64-cc
export CARGO_TARGET_DIR=$OUT/location-target
(cd "$TOP/devices/tetris/gps/location" && cargo build --release --locked --offline --target aarch64-unknown-linux-gnu)
BIN=$CARGO_TARGET_DIR/aarch64-unknown-linux-gnu/release/tetris-location
SSH=(ssh -i "$TOP/vault/keys/tetris_ed25519" -o BatchMode=yes "$HOST")
"${SSH[@]}" 'cat > /usr/local/bin/tetris-location.new && chmod 755 /usr/local/bin/tetris-location.new && mv /usr/local/bin/tetris-location.new /usr/local/bin/tetris-location' < "$BIN"
"${SSH[@]}" 'cat > /etc/systemd/system/tetris-location.service && systemctl daemon-reload && systemctl enable tetris-location.service && systemctl restart tetris-location.service' \
    < "$TOP/devices/tetris/rootfs/etc/systemd/system/tetris-location.service"
