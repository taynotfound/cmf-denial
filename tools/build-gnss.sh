#!/bin/bash
# GNSS user space for the phone, from Titan 2's titan2-gnss and
# titan2-vendor-runtime (same MT6878; github.com/Serlk): the property service,
# log collector and init-socket helper for running MediaTek's mnld in a vendor
# chroot, and t2-gnssd, which loads the vendor GPS HAL through
# bionic_translation (with Titan 2's vendor-profile patches) and serves NMEA on
# /run/t2-gnss/nmea.sock for GeoClue.
#
# Built on the phone: bionic_translation needs GCC (its copyable-function
# sections use a GCC-only trick that clang takes literally), and the phone has
# GCC. Small C only, a few minutes. The vendor root itself is made on the
# phone from its own partitions by cmf-vendor-up (devices/tetris/rootfs).
#
# usage: tools/build-gnss.sh [root@10.77.71.2]
set -euo pipefail
TOP=$(cd "$(dirname "$0")/.." && pwd)
HOST=${1:-root@10.77.71.2}
SRC=$TOP/out/gnss/src
SSH=(ssh -i "$TOP/vault/keys/tetris_ed25519" -o StrictHostKeyChecking=accept-new "$HOST")

TITAN2_GNSS_REV=f61c9d4b55e56aab31e3dd68359baad50bb7e047
TITAN2_TOOLS_REV=d3f83853e8f01f7ab197faa5756c0a5945d2cd7a
# The snapshot Titan 2's bionic_translation patches are made for.
BIONIC_TRANSLATION_REV=ee37eb21c91409fe0eed833d0a5a0aa6b931bb7b

mkdir -p "$SRC"
fresh() {  # fresh DIR URL REV: a clean checkout of REV
    [ -d "$1/.git" ] || git clone -q "$2" "$1"
    git -C "$1" fetch -q origin "$3" 2>/dev/null || true
    git -C "$1" checkout -q -f "$3"
    git -C "$1" clean -qfdx
}
fresh "$SRC/titan2-gnss" https://github.com/Serlk/titan2-gnss.git $TITAN2_GNSS_REV
fresh "$SRC/titan2-tools" https://github.com/Serlk/titan2-tools.git $TITAN2_TOOLS_REV
fresh "$SRC/bionic_translation" https://gitlab.com/android_translation_layer/bionic_translation.git \
    $BIONIC_TRANSLATION_REV
VR=$SRC/titan2-tools/tools/titan2-vendor-runtime
for p in "$VR"/patches/bionic_translation/0*.patch; do
    git -C "$SRC/bionic_translation" apply "$p"
done

# Our files next to theirs: board properties for this phone instead of the Titan 2's.
mkdir -p "$SRC/cmf"
cp "$TOP/devices/tetris/gps/00-base.props" "$SRC/cmf/"

tar -C "$SRC" --exclude=.git -czf - titan2-gnss titan2-tools bionic_translation cmf | "${SSH[@]}" 'set -e
    pacman -Q meson ninja make >/dev/null 2>&1 || pacman -S --noconfirm --needed meson ninja make
    B=/var/tmp/cmf-gnss-build; rm -rf $B; mkdir -p $B; tar -xzf - -C $B; cd $B
    meson setup bionic_translation/build bionic_translation --prefix=/usr --buildtype=release >/dev/null 2>&1
    ninja -C bionic_translation/build -j4 >/dev/null
    meson install -C bionic_translation/build >/dev/null
    ldconfig
    VR=titan2-tools/tools/titan2-vendor-runtime
    make -s -C $VR
    make -s -C titan2-gnss VENDOR_RUNTIME=$B/$VR
    # GNU grep takes the .MD5 files of the EPO server for binary; busybox grep does not.
    sed -i "s/grep -o -m1 /grep -a -o -m1 /" titan2-gnss/epo/t2-epo-fetch
    install -m755 titan2-gnss/epo/t2-epo-fetch /usr/bin/
    install -m755 $VR/t2-propd $VR/t2-logd $VR/t2-vendor-setup titan2-gnss/t2-gnssd titan2-gnss/t2-initsock /usr/bin/
    S=/usr/share/titan2-vendor-runtime
    install -Dm644 titan2-gnss/files/gnss-files.txt $S/files.d/gnss.txt
    install -Dm644 titan2-gnss/files/gnss.props $S/props.d/gnss.props
    install -Dm644 cmf/00-base.props $S/props.d/00-base.props
    install -Dm644 $VR/titan2-vendor.cfg /etc/bionic_translation/cfg.d/titan2-vendor.cfg
    pacman -Q geoclue >/dev/null 2>&1 || pacman -S --noconfirm --needed geoclue
    cd / && rm -rf $B
    echo installed'
