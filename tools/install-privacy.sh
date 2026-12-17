#!/bin/bash
# Build tetris-privacy (devices/tetris/privacy) for the phone and install it: the daemon, its switch script, the unit,
# the drop-ins that keep switched-off services from starting, and the D-Bus policy.
# usage: tools/install-privacy.sh [root@10.77.71.2]
set -euo pipefail
TOP=$(cd "$(dirname "$0")/.." && pwd)
HOST=${1:-root@10.77.71.2}
OUT=$TOP/out
export RUSTC=$OUT/rust/tc/bin/rustc
export CC_aarch64_unknown_linux_gnu=$OUT/rust/aarch64-cc
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=$OUT/rust/aarch64-cc
export CARGO_TARGET_DIR=$OUT/privacy-target
(cd "$TOP/devices/tetris/privacy" && cargo build --release --locked --offline --target aarch64-unknown-linux-gnu)
BIN=$CARGO_TARGET_DIR/aarch64-unknown-linux-gnu/release/tetris-privacy
R=$TOP/devices/tetris/rootfs
SSH=(ssh -i "$TOP/vault/keys/tetris_ed25519" -o BatchMode=yes "$HOST")
put() { "${SSH[@]}" "mkdir -p '$(dirname "$2")' && cat > '$2.new' && chmod $3 '$2.new' && mv '$2.new' '$2'" < "$1"; }
put "$BIN" /usr/local/bin/tetris-privacy 755
put "$TOP/devices/tetris/privacy/switch" /usr/local/lib/tetris-privacy/switch 755
put "$R/etc/systemd/system/tetris-privacy.service" /etc/systemd/system/tetris-privacy.service 644
put "$R/etc/dbus-1/system.d/org.tetris.Privacy1.conf" /etc/dbus-1/system.d/org.tetris.Privacy1.conf 644
for u in braun cmf-mnld cmf-gnss tetris-modem ModemManager cmf-bluetooth; do
    put "$R/etc/systemd/system/$u.service.d/50-tetris-privacy.conf" "/etc/systemd/system/$u.service.d/50-tetris-privacy.conf" 644
done
"${SSH[@]}" 'systemctl daemon-reload && systemctl reload dbus && systemctl enable tetris-privacy.service && systemctl restart tetris-privacy.service'
