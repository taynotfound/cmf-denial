#!/bin/bash
# Build Serlk's titan2-tools modem helpers (t2-ccci-fsd, t2-ccci-rpcd, t2-modemd, t2-speechd) on the phone and install
# them to /usr/local/lib/cmf-modem, where tetris-modem-start (devices/tetris/rootfs/usr/local/sbin) and
# tetris-speechd.service run them.
# usage: [TOOLS="speechd"] tools/build-modem.sh [root@10.77.71.2]   (TOOLS: a subset, e.g. not the running file server)
set -euo pipefail
TOP=$(cd "$(dirname "$0")/.." && pwd)
HOST=${1:-root@10.77.71.2}
SRC=$TOP/out/modem/src
TOOLS=${TOOLS:-ccci-fsd ccci-rpcd modemd speechd}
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
# shellcheck disable=SC2086
tar -C "$SRC/titan2-tools/tools" -czf - $TOOLS | "${SSH[@]}" "set -e
    pacman -Q gcc make alsa-lib >/dev/null 2>&1 || pacman -S --noconfirm --needed gcc make alsa-lib
    B=/var/tmp/cmf-modem-build; rm -rf \$B; mkdir -p \$B; tar -xzf - -C \$B
    install -d /usr/local/lib/cmf-modem
    for d in $TOOLS; do make -s -C \$B/\$d; install -m755 \$B/\$d/t2-\$d /usr/local/lib/cmf-modem/; done
    rm -rf \$B"
echo "installed to $HOST:/usr/local/lib/cmf-modem"
