#!/bin/bash
# Build Serlk's titan2-tools modem helpers (t2-ccci-fsd, t2-ccci-rpcd, t2-modemd) on the phone and install them to
# /usr/local/lib/cmf-modem, where tetris-modem-start (devices/tetris/rootfs/usr/local/sbin) runs them.
# usage: tools/build-modem.sh [root@10.77.71.2]
set -euo pipefail
TOP=$(cd "$(dirname "$0")/.." && pwd)
HOST=${1:-root@10.77.71.2}
SRC=$TOP/out/modem/src
SSH=(ssh -i "$TOP/vault/keys/tetris_ed25519" -o StrictHostKeyChecking=accept-new "$HOST")
TITAN2_TOOLS_REV=d3f83853e8f01f7ab197faa5756c0a5945d2cd7a
mkdir -p "$SRC"
[ -d "$SRC/titan2-tools/.git" ] || git clone -q https://github.com/Serlk/titan2-tools.git "$SRC/titan2-tools"
git -C "$SRC/titan2-tools" fetch -q origin "$TITAN2_TOOLS_REV" 2>/dev/null || true
git -C "$SRC/titan2-tools" checkout -q -f "$TITAN2_TOOLS_REV"
git -C "$SRC/titan2-tools" clean -qfdx
# Our patches to the tools (devices/tetris/modem), against tools/ of that revision.
for p in "$TOP"/devices/tetris/modem/*.patch; do
    git -C "$SRC/titan2-tools" apply --directory=tools -p1 "$p"
done
tar -C "$SRC/titan2-tools/tools" -czf - ccci-fsd ccci-rpcd modemd | "${SSH[@]}" 'set -e
    pacman -Q gcc make >/dev/null 2>&1 || pacman -S --noconfirm --needed gcc make
    B=/var/tmp/cmf-modem-build; rm -rf $B; mkdir -p $B; tar -xzf - -C $B
    for d in ccci-fsd ccci-rpcd modemd; do make -s -C $B/$d; done
    install -d /usr/local/lib/cmf-modem
    install -m755 $B/ccci-fsd/t2-ccci-fsd $B/ccci-rpcd/t2-ccci-rpcd $B/modemd/t2-modemd /usr/local/lib/cmf-modem/
    rm -rf $B'
echo "installed to $HOST:/usr/local/lib/cmf-modem"
