#!/bin/bash
# Install tetris-callaudio (devices/tetris/callaudio) in place of phonewave's callaudio, which needs a UCM verb this card lacks.
# usage: tools/install-callaudio.sh [root@10.77.71.2]
set -euo pipefail
TOP=$(cd "$(dirname "$0")/.." && pwd)
HOST=${1:-root@10.77.71.2}
R=$TOP/devices/tetris/rootfs/etc/systemd
OUT=$TOP/out
export RUSTC=$OUT/rust/tc/bin/rustc
export CC_aarch64_unknown_linux_gnu=$OUT/rust/aarch64-cc
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=$OUT/rust/aarch64-cc
export CARGO_TARGET_DIR=$OUT/callaudio-target
(cd "$TOP/devices/tetris/callaudio" && cargo build --release --locked --offline --target aarch64-unknown-linux-gnu)
BIN=$CARGO_TARGET_DIR/aarch64-unknown-linux-gnu/release/tetris-callaudio
SSH=(ssh -i "$TOP/vault/keys/tetris_ed25519" -o BatchMode=yes "$HOST")
"${SSH[@]}" 'cat > /usr/local/bin/tetris-callaudio.new && chmod 755 /usr/local/bin/tetris-callaudio.new && mv /usr/local/bin/tetris-callaudio.new /usr/local/bin/tetris-callaudio' < "$BIN"
"${SSH[@]}" 'cat > /etc/systemd/system/tetris-speechd.service' < "$R/system/tetris-speechd.service"
"${SSH[@]}" 'cat > /etc/systemd/user/tetris-callaudio.service' < "$R/user/tetris-callaudio.service"
"${SSH[@]}" 'mkdir -p /etc/systemd/user/default.target.wants &&
  ln -sfn ../tetris-callaudio.service /etc/systemd/user/default.target.wants/tetris-callaudio.service &&
  ln -sfn /dev/null /etc/systemd/user/callaudio.service &&
  systemctl daemon-reload && systemctl restart tetris-speechd.service &&
  systemctl --user -M tay@ daemon-reload && systemctl --user -M tay@ stop callaudio.service;
  systemctl --user -M tay@ restart tetris-callaudio.service'
