#!/bin/bash
# Build tetris-dmail (devices/tetris/dmail) for the phone and install it with its unit; it replaces tetris-dmail.
# usage: tools/install-dmail.sh [root@10.77.71.2]
set -euo pipefail
TOP=$(cd "$(dirname "$0")/.." && pwd)
HOST=${1:-root@10.77.71.2}
OUT=$TOP/out
export RUSTC=$OUT/rust/tc/bin/rustc
export CC_aarch64_unknown_linux_gnu=$OUT/rust/aarch64-cc
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=$OUT/rust/aarch64-cc
export CARGO_TARGET_DIR=$OUT/dmail-target
(cd "$TOP/devices/tetris/dmail" && cargo build --release --locked --offline --target aarch64-unknown-linux-gnu)
BIN=$CARGO_TARGET_DIR/aarch64-unknown-linux-gnu/release/tetris-dmail
SSH=(ssh -i "$TOP/vault/keys/tetris_ed25519" -o BatchMode=yes "$HOST")
"${SSH[@]}" 'cat > /usr/local/bin/tetris-dmail.new && chmod 755 /usr/local/bin/tetris-dmail.new && mv /usr/local/bin/tetris-dmail.new /usr/local/bin/tetris-dmail' < "$BIN"
"${SSH[@]}" 'cat > /etc/systemd/system/tetris-dmail.service && { systemctl disable --now tetris-location.service 2>/dev/null; rm -f /etc/systemd/system/tetris-location.service /usr/local/bin/tetris-location; } && systemctl daemon-reload && systemctl enable tetris-dmail.service && systemctl restart tetris-dmail.service' \
    < "$TOP/devices/tetris/rootfs/etc/systemd/system/tetris-dmail.service"
