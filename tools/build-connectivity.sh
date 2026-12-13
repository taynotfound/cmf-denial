#!/bin/bash
# Build the MediaTek Wi-Fi/Bluetooth modules (Nothing's GPL release plus
# cmf-mainline's patches) against the kernel build tools/build-kernel.sh just made,
# and install them, the bring-up script and the phone's firmware into MODROOT.
#
# usage: tools/build-connectivity.sh MODROOT
#   MODROOT/lib/modules/cmf-wifi/<release>/   vendor modules, SHA256SUMS
#   MODROOT/lib/modules/cmf-wifi/cmf-wifi-calibrate
#   MODROOT/lib/modules/<release>/firmware/   Wi-Fi/BT firmware and NVRAM
# On the phone the tree is mounted at /usr/lib/modules.
set -euo pipefail

MODROOT=${1:?usage: $0 MODROOT}
TOP=$(cd "$(dirname "$0")/.." && pwd)
K=$TOP/out/kernel
BSP=$TOP/out/bsp
C=$TOP/refs/cmf-mainline/drivers-oot/connectivity
VENDOR=$TOP/vault/phone/vendor-files
REL=$(cat "$K/out/include/config/kernel.release")
# The release whose connectivity tree matches cmf-mainline's fingerprint
# (docs/PROVENANCE.md there): 1c5d154b…, 4433 files.
BRANCH=mt6878/Tetris/16b

# Nothing's sources, laid out as the patches expect, built once.
if [ ! -e "$BSP/.patched" ]; then
    rm -rf "$BSP" && mkdir -p "$BSP/vendor/mediatek/kernel_modules" "$BSP/kernel_device_modules-6.1"
    src=$TOP/out/nothing-modules
    [ -d "$src/.git" ] || git clone --filter=blob:none -b "$BRANCH" \
        https://github.com/NothingOSS/android_kernel_modules_nothing_mt6878.git "$src"
    git -C "$src" archive "origin/$BRANCH" connectivity | tar -x -C "$BSP/vendor/mediatek/kernel_modules"
    dev=$TOP/out/nothing-device-modules
    if [ ! -d "$dev/.git" ]; then
        git clone --filter=blob:none --no-checkout --depth 1 -b "$BRANCH" \
            https://github.com/NothingOSS/android_kernel_device_modules_6.1_nothing_mt6878.git "$dev"
        git -C "$dev" sparse-checkout set drivers/misc/mediatek include drivers/memory/mediatek drivers/gpu/drm/mediatek
        git -C "$dev" checkout -q
    fi
    git -C "$dev" archive HEAD drivers/misc/mediatek include drivers/memory/mediatek drivers/gpu/drm/mediatek | tar -x -C "$BSP/kernel_device_modules-6.1"
    sum=$(cd "$BSP/vendor/mediatek/kernel_modules/connectivity" &&
        find . -type f \( -name '*.c' -o -name '*.h' -o -name Kbuild -o -name Makefile \) -print0 |
        xargs -0 sha256sum | LC_ALL=C sort -k2 | sha256sum | cut -d' ' -f1)
    [ "$sum" = 1c5d154b9d3c29ba556f2774c016c4900db226392bb27a4062c04739e927a821 ] ||
        { echo "connectivity tree fingerprint $sum does not match"; exit 1; }
    patch -s -d "$BSP" -p1 < "$C/mt6878-wifi-linux-7.2.patch"
    patch -s -d "$BSP/vendor/mediatek/kernel_modules/connectivity" -p1 < "$C/mt6878-wifi-module-probe.patch"
    patch -s -d "$BSP/vendor/mediatek/kernel_modules/connectivity/bt/mt66xx" -p1 < "$C/mt6878-bt-calibration-mainline.patch"
    touch "$BSP/.patched"
fi

D=$BSP/kernel_device_modules-6.1
V=$BSP/vendor/mediatek/kernel_modules/connectivity
ADP=$D/drivers/misc/mediatek/connectivity
# This phone's own fixes (devices/tetris/connectivity), each applied once.
for p in "$TOP"/devices/tetris/connectivity/*.patch; do
    m=$BSP/.applied-$(basename "$p")
    [ -e "$m" ] || { patch -s -d "$V" -p1 < "$p"; touch "$m"; }
done
# Kbuild does not rebuild these out-of-tree objects when the kernel config
# changes (struct layouts move, e.g. CONFIG_DMA_CMA adds a field to struct
# device), so clean them whenever autoconf.h differs from the last build.
CONF=$(sha256sum "$K/out/include/generated/autoconf.h" | cut -d' ' -f1)
build() {
    local dir=$1; shift
    local args=(-C "$K/linux" O="$K/out" ARCH=arm64 LLVM=1 M="$dir" TOP="$BSP"
        DEVICE_MODULES_PATH="$D" KCFLAGS=-Wno-error=missing-prototypes "$@")
    if [ "$(cat "$dir/.kconfig" 2>/dev/null)" != "$CONF" ]; then
        # Not make clean: it misses objects behind symlinks (bt's 6878/btif).
        find -L "$dir" \( -name '*.o' -o -name '*.ko' -o -name '*.mod' -o -name '.*.cmd' \) -delete
        echo "$CONF" > "$dir/.kconfig"
    fi
    make -j"$(nproc)" "${args[@]}" modules
}
build "$ADP" CONFIG_MTK_COMBO=m
build "$V/connfem"
build "$V/conninfra" CONFIG_MTK_COMBO_CHIP_CONSYS_6878=y "KBUILD_EXTRA_SYMBOLS=$ADP/Module.symvers"
build "$V/wlan/adaptor" CONNAC_VER=2_0 MODULE_NAME=wmt_chrdev_wifi_connac2 \
    "KBUILD_EXTRA_SYMBOLS=$ADP/Module.symvers $V/conninfra/Module.symvers"
build "$V/wlan/core/gen4m" MODULE_NAME=wlan_drv_gen4m_6878 SEGMENT=SP \
    DRIVER_BUILD_DATE=20261213000000 CONFIG_MTK_CONNSYS_DEDICATED_LOG_PATH=y \
    CONFIG_MODIFY_TX_POWER_BY_BAT_VOLT=n \
    "KBUILD_EXTRA_SYMBOLS=$ADP/Module.symvers $V/conninfra/Module.symvers $V/connfem/Module.symvers $V/wlan/adaptor/Module.symvers"
build "$V/bt/mt66xx/6878" \
    "KBUILD_EXTRA_SYMBOLS=$ADP/Module.symvers $V/conninfra/Module.symvers $V/connfem/Module.symvers"
# GNSS data link: its Kbuild expects an in-tree build, so the folders it
# derives from $(srctree) are passed in; gps-sip.h adds the SiP call ID.
G=$V/gps/data_link/plat/v051
build "$G" CONFIG_MTK_GPS_SUPPORT=y GPS_SRC_FOLDER="$V/gps/data_link" CONNINFRA_SRC_FOLDER="$V/conninfra" \
    "KCFLAGS=-Wno-error=missing-prototypes -I$G -I$G/inc -I$G/hw/inc -include $TOP/devices/tetris/gps/gps-sip.h" \
    "KBUILD_EXTRA_SYMBOLS=$ADP/Module.symvers $V/conninfra/Module.symvers"

# Outside <release>/ so depmod and udev never load them early: the vendor
# probe is one-shot and must wait for its suppliers.
M=$MODROOT/lib/modules/cmf-wifi/$REL
rm -rf "$MODROOT/lib/modules/cmf-wifi" && mkdir -p "$M"
for ko in "$ADP/connadp.ko" "$V/connfem/connfem.ko" "$V/conninfra/conninfra.ko" \
          "$V/wlan/adaptor/wmt_chrdev_wifi_connac2.ko" "$V/wlan/core/gen4m/wlan_drv_gen4m_6878.ko" \
          "$V/bt/mt66xx/6878/bt_drv_6878.ko" "$G/gps_drv_dl_v051.ko"; do
    out=$M/${ko##*/}
    llvm-objcopy --strip-debug --remove-section=.BTF --remove-section=.BTF.base "$ko" "$out"
    "$K/out/scripts/sign-file" sha512 "$K/out/certs/signing_key.pem" "$K/out/certs/signing_key.x509" "$out"
    [ "$(modinfo -F vermagic "$out" | cut -d' ' -f1)" = "$REL" ]
done
(cd "$M" && sha256sum ./*.ko > SHA256SUMS)
# BusyBox dd: /dev/wmtWifi rejects the coreutils dd write (cmf-mainline's finding).
install -m 0755 "$TOP/out/busybox" "$MODROOT/lib/modules/cmf-wifi/busybox"
install -m 0755 "$TOP/devices/tetris/connectivity/cmf-wifi-calibrate" "$MODROOT/lib/modules/cmf-wifi/"

# Firmware from the user's own phone, never from git.
FW=$MODROOT/lib/modules/$REL/firmware
mkdir -p "$FW"
for f in soc7_0_ram_mcu_1_1_hdr.bin soc7_0_ram_mcu_1a_1_hdr.bin soc7_0_ram_mcu_1b_1_hdr.bin \
         soc7_0_ram_bt_1_1_hdr.bin soc7_0_ram_bt_1a_1_hdr.bin soc7_0_ram_bt_1b_1_hdr.bin \
         BT_FW.cfg wifi.cfg conninfra.cfg connfem.cfg; do
    tar -xf "$VENDOR/vendor-firmware.tar" -O "firmware/$f" > "$FW/$f"
done
install -m 0644 "$VENDOR/WIFI.nvram" "$FW/cmf-wifi-nvram.bin"

# Bluetooth: the vendor driver speaks H4 on /dev/stpbt; cmf-mainline's bridge
# hands it to the kernel through hci_vhci.
install -m 0755 "$TOP/refs/cmf-mainline/rootfs/overlay/opt/cmf-bluetooth/cmf-bluetooth-hci.py" \
    "$MODROOT/lib/modules/cmf-wifi/"
