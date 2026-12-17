#!/bin/bash
# Copy Android's /vendor/etc/md (the modem's R: drive: APN, PLMN and certificate tables) from the phone's own
# vendor_a inside super to /usr/local/lib/cmf-modem/etc_md, where tetris-modem-start serves it. Everything is read
# only: super's partition table is parsed, vendor_a is mounted through a read-only loop with ro,noload. Not in git.
# usage: tools/copy-modem-vendor.sh [root@10.77.71.2]
set -euo pipefail
TOP=$(cd "$(dirname "$0")/.." && pwd)
HOST=${1:-root@10.77.71.2}
ssh -i "$TOP/vault/keys/tetris_ed25519" -o StrictHostKeyChecking=accept-new "$HOST" 'set -e
ext=$(python3 -I - /dev/disk/by-partlabel/super <<"PY"
import struct, sys
f = open(sys.argv[1], "rb")
f.seek(4096); assert struct.unpack_from("<I", f.read(4096), 0)[0] == 0x616c4467, "no LP geometry"
f.seek(3 * 4096); h = f.read(4096)
magic, _, _, hsz = struct.unpack_from("<IHHI", h, 0); assert magic == 0x414C5030, "no LP header"
tsz = struct.unpack_from("<I", h, 44)[0]
po, pn, ps, eo, en, es = struct.unpack_from("<6I", h, 80)
f.seek(3 * 4096 + hsz); t = f.read(tsz)
for i in range(pn):
    b = po + i * ps
    if t[b:b + 36].split(b"\0")[0] == b"vendor_a":
        _, fe, ne, _ = struct.unpack_from("<4I", t, b + 36)
        assert ne == 1, "vendor_a has %d extents" % ne
        n, kind, start, _ = struct.unpack_from("<QIQI", t, eo + fe * es)
        print(start * 512, n * 512)
PY
)
set -- $ext; [ -n "${2:-}" ]
L=$(losetup -r -f --show -o "$1" --sizelimit "$2" /dev/disk/by-partlabel/super)
m=$(mktemp -d); mount -t ext4 -o ro,noload "$L" "$m"
rm -rf /usr/local/lib/cmf-modem/etc_md; cp -a "$m/etc/md" /usr/local/lib/cmf-modem/etc_md
umount "$m"; losetup -d "$L"; rmdir "$m"
du -sh /usr/local/lib/cmf-modem/etc_md'
