#!/bin/bash
# Flash a test image to boot_a from Linux on the phone, then reboot.
# No fastboot round trip: systemd's shutdown can hang on this phone, and
# fastboot needs someone at the buttons when it does.
# usage: tools/flash-boot.sh NNNN [root@10.77.71.2]
set -euo pipefail
TOP=$(cd "$(dirname "$0")/.." && pwd)
IMG=$TOP/vault/images/tetris-${1:?usage: $0 NNNN [host]}/boot.img
HOST=${2:-root@10.77.71.2}
SSH=(ssh -i "$TOP/vault/keys/tetris_ed25519" -o StrictHostKeyChecking=accept-new "$HOST")
SUM=$(sha256sum "$IMG" | cut -d' ' -f1)
SIZE=$(stat -c %s "$IMG")
"${SSH[@]}" "cat > /tmp/boot.img" < "$IMG"
# Only boot_a; check the copy and the write before rebooting.
"${SSH[@]}" "set -e
    P=/dev/disk/by-partlabel/boot_a
    [ \$(sha256sum /tmp/boot.img | cut -d' ' -f1) = $SUM ]
    [ \$(blockdev --getsize64 \$P) -ge $SIZE ]
    dd if=/tmp/boot.img of=\$P bs=4M conv=fsync status=none
    [ \$(head -c $SIZE \$P | sha256sum | cut -d' ' -f1) = $SUM ]
    rm /tmp/boot.img
    echo 'boot_a written, rebooting'
    sync
    (sleep 1; echo b > /proc/sysrq-trigger) >/dev/null 2>&1 &"
