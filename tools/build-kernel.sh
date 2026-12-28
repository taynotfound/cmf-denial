#!/bin/bash
# Build a tetris boot image: cmf-mainline's kernel, DTB and boot shim, with our
# patches (devices/tetris/cmf-mainline/ and devices/tetris/kernel/).
#
# usage: tools/build-kernel.sh NNNN
#        KERNEL_BRANCH=tetris/v7.3 tools/build-kernel.sh NNNN   (Track B kernel)
#        KERNEL_BRANCH=tetris/v7.4-wip tools/build-kernel.sh NNNN   (Linux 7.4, upstream PMIC drivers)
#   writes vault/images/tetris-NNNN/boot.img
#
# Needs: refs/cmf-mainline (tools/fetch-references.sh cmf-mainline), clang/lld,
# flex, bison, bc, dtc or the kernel's own, mkbootimg, avbtool, zstd, openssl.
# Inputs that are not in git:
#   BUSYBOX   static arm64 busybox (default: out/busybox)
#   vault/phone/vendor-files/vendor-firmware.tar   from the phone (speaker tuning)
#   vault/keys/avb.pem                              generated on first run
# Linux firmware for the GPU comes from the host's linux-firmware package.
set -euo pipefail

N=${1:?usage: $0 NNNN}
TOP=$(cd "$(dirname "$0")/.." && pwd)
WORK=$TOP/out/kernel
SRC=$WORK/cmf-src
OUT=$TOP/vault/images/tetris-$N
BUSYBOX=${BUSYBOX:-$TOP/out/busybox}
KEY=$TOP/vault/keys/avb.pem

[ -d "$TOP/refs/cmf-mainline/.git" ] || { echo "run tools/fetch-references.sh cmf-mainline"; exit 1; }
[ ! -e "$OUT/boot.img" ] || { echo "$OUT/boot.img exists; image numbers are never reused"; exit 1; }
mkdir -p "$WORK" "$OUT" "$(dirname "$KEY")"

# cmf-mainline at the pinned commit, plus our patches.
rm -rf "$SRC" && mkdir -p "$SRC"
git -C "$TOP/refs/cmf-mainline" archive HEAD | tar -x -C "$SRC"
for p in "$TOP"/devices/tetris/cmf-mainline/*.patch; do
    patch -d "$SRC" -p1 --no-backup-if-mismatch < "$p"
done
# Our kernel patches go behind cmf-mainline's series (git am, in name order).
cp "$TOP"/devices/tetris/kernel/*.patch "$SRC/kernel/patches/"
# cmf-dmarea is only for the reserved-file root in Android's /data, which this
# phone does not use; drop it so no aarch64 gcc is needed.
sed -i -e '/cmf-dmarea/d' "$SRC/scripts/build-kernel.sh"
# Track B: KERNEL_BRANCH names a branch of out/kernel/linux (tetris/v7.3, our patches on linux-perpetua) to
# build instead of cmf-mainline's base commit and patch series. Everything else stays the same.
if [ -n "${KERNEL_BRANCH:-}" ]; then
    git -C "$WORK/linux" rev-parse -q --verify "$KERNEL_BRANCH^{commit}" >/dev/null
    sed -i -e '/^git -C linux checkout -q "\$BASE_COMMIT"$/d' -e '/^git -C linux checkout -q -B cmf "\$BASE_COMMIT"$/d' \
        -e "s|^git -C linux -c user.name=build .* am .*|git -C linux checkout -q --detach $KERNEL_BRANCH|" \
        "$SRC/scripts/build-kernel.sh"
    grep -q "checkout -q --detach $KERNEL_BRANCH" "$SRC/scripts/build-kernel.sh"
    ! grep -q 'BASE_COMMIT"$' "$SRC/scripts/build-kernel.sh"
    # With upstream's chained RCS dispatch in the PMIF (tetris/v7.4-wip), the PMICs go under upstream's SPMI PMIC
    # core (RTC and its alarm, audio clock, keys, MT6363 regulators) in place of our own drivers, and the
    # MT6375 under upstream's MFD and charger, our gauge as its child. Our nested
    # dispatch (tetris/v7.3) drops the core's interrupts.
    if git -C "$WORK/linux" grep -q 'mtk_spmi_handle_chained_irq' "$KERNEL_BRANCH" -- drivers/spmi/spmi-mtk-pmif.c; then
        for p in "$TOP"/devices/tetris/cmf-mainline/upstream-pmic/*.patch; do
            patch -d "$SRC" -p1 --no-backup-if-mismatch < "$p"
        done
        printf 'CONFIG_MFD_MTK_SPMI_PMIC=y\nCONFIG_REGULATOR_MT6363=y\nCONFIG_MFD_MT6375=y\nCONFIG_CHARGER_MT6375=y\n' >> "$SRC/kernel/config-7.2.0-cmf"
    fi
fi
# PHONEWAVE_RAMDISK=FILE: Phonewave's shared early userspace (image/init-boot --ramdisk, legacy LZ4) becomes the
# built-in initramfs in place of cmf-mainline's. It cannot ride in boot.img's ramdisk: the cmf shim swaps in its
# own DTB, so LK's initrd never reaches Linux.
if [ -n "${PHONEWAVE_RAMDISK:-}" ]; then
    lz4 -dcq "$PHONEWAVE_RAMDISK" > "$WORK/phonewave-ramdisk.cpio"
    cpio -it --quiet < "$WORK/phonewave-ramdisk.cpio" | grep -qx init
    python3 - "$SRC/scripts/build-kernel.sh" <<'EOF'
import sys
p = sys.argv[1]; s = open(p).read()
a = 'CONFIG_INITRAMFS_SOURCE=\\"$WORK/initramfs.list\\"'
assert s.count(a) == 1
open(p, "w").write(s.replace(a, 'CONFIG_INITRAMFS_SOURCE=\\"$WORK/phonewave-ramdisk.cpio\\"'))
EOF
fi
# The device's boot tail (devices/tetris/boot/tail) goes into the initramfs as /tail.
python3 - "$SRC/scripts/build-kernel.sh" "$TOP/devices/tetris/boot/tail" <<'EOF'
import os, sys
script, tail = sys.argv[1], sys.argv[2]
lines = ["dir /tail 0755 0 0"]
for d, dirs, files in sorted(os.walk(tail)):
    dirs.sort()
    for n in dirs + sorted(files):
        p = os.path.join(d, n); rel = os.path.relpath(p, tail)
        if os.path.islink(p):
            lines.append(f"slink /tail/{rel} {os.readlink(p)} 0777 0 0")
        elif os.path.isdir(p):
            lines.append(f"dir /tail/{rel} 0755 0 0")
        else:
            lines.append(f"file /tail/{rel} {p} 0644 0 0")
s = open(script).read()
anchor = 'if [ -n "$AREA" ]; then\n'
assert s.count(anchor) == 1
block = "cat >> initramfs.list <<'TAIL'\n" + "\n".join(lines) + "\nTAIL\n"
open(script, "w").write(s.replace(anchor, block + anchor))
EOF

# erofs built in: it mounts the module tail, so it cannot be a module itself.
sed -i -e 's/^CONFIG_EROFS_FS=m$/CONFIG_EROFS_FS=y/' "$SRC/kernel/config-7.2.0-cmf"
# Landlock: pacman 7 sandboxes its downloads with it and refuses to sync without.
sed -i -e 's/^# CONFIG_SECURITY_LANDLOCK is not set$/CONFIG_SECURITY_LANDLOCK=y/' "$SRC/kernel/config-7.2.0-cmf"
grep -q '^CONFIG_SECURITY_LANDLOCK=y$' "$SRC/kernel/config-7.2.0-cmf"
# System sleep past the display power domain: cmf-mainline keeps it refused
# unless this is set; its noirq phase leaves DISP power to the runtime cycle.
sed -i -e 's/^CONFIG_CMDLINE="\(.*\)"$/CONFIG_CMDLINE="\1 mtk_pm_domains.disp_system_sleep=1"/' "$SRC/kernel/config-7.2.0-cmf"
grep -q '^CONFIG_CMDLINE=".* mtk_pm_domains.disp_system_sleep=1"$' "$SRC/kernel/config-7.2.0-cmf"
# Camera (devices/tetris/camera/cmf_cam.c): media controller, V4L2 subdev nodes,
# vb2-dma-contig (only selectable through a driver: vivid) and CMA for the
# 5-6 MB frame buffers. Later lines win over the ones above them.
cat >> "$SRC/kernel/config-7.2.0-cmf" <<'CAMERA'
CONFIG_CMA=y
CONFIG_DMA_CMA=y
CONFIG_CMA_SIZE_MBYTES=96
CONFIG_MEDIA_SUPPORT=m
CONFIG_MEDIA_SUPPORT_FILTER=y
CONFIG_MEDIA_CAMERA_SUPPORT=y
CONFIG_MEDIA_TEST_SUPPORT=y
CONFIG_MEDIA_CONTROLLER=y
CONFIG_VIDEO_DEV=m
CONFIG_VIDEO_V4L2_SUBDEV_API=y
CONFIG_V4L_TEST_DRIVERS=y
CONFIG_VIDEO_VIVID=m
CAMERA
# Droidloom's Mali backend allocates Android's buffers from /dev/dma_heap/system.
cat >> "$SRC/kernel/config-7.2.0-cmf" <<'DROIDLOOM'
CONFIG_DMABUF_HEAPS=y
CONFIG_DMABUF_HEAPS_SYSTEM=y
DROIDLOOM
# phonewave-encryption: fscrypt v2 folders (AES-256-XTS/CTS, IV_INO_LBLK_64). No UFS inline
# crypto on this port yet, so blk-crypto-fallback does the work if the root is ever mounted inlinecrypt.
cat >> "$SRC/kernel/config-7.2.0-cmf" <<'FSCRYPT'
CONFIG_FS_ENCRYPTION=y
CONFIG_FS_ENCRYPTION_INLINE_CRYPT=y
CONFIG_BLK_INLINE_ENCRYPTION=y
CONFIG_BLK_INLINE_ENCRYPTION_FALLBACK=y
FSCRYPT
# CPU throttling from the LVTS zones (cooling-maps on the cpufreq policies).
cat >> "$SRC/kernel/config-7.2.0-cmf" <<'THERMAL'
CONFIG_CPU_THERMAL=y
CONFIG_CPU_FREQ_THERMAL=y
THERMAL
# Bluetooth headsets' call profile (HFP) runs over RFCOMM; BNEP for tethering.
cat >> "$SRC/kernel/config-7.2.0-cmf" <<'BLUETOOTH'
CONFIG_BT_RFCOMM=m
CONFIG_BT_RFCOMM_TTY=y
CONFIG_BT_BNEP=m
CONFIG_BT_BNEP_MC_FILTER=y
CONFIG_BT_BNEP_PROTO_FILTER=y
# SCO voice to and from connsys SRAM (stock: btcvsd_snd).
CONFIG_SND_SOC_MTK_BTCVSD=m
BLUETOOTH
# Build the modules with the Image.
sed -i -e 's/-j"$(nproc)" Image$/-j"$(nproc)" Image modules/' "$SRC/scripts/build-kernel.sh"
grep -q 'Image modules$' "$SRC/scripts/build-kernel.sh"

# Firmware built into the kernel.
FW=$WORK/firmware
mkdir -p "$FW/arm/mali/arch11.8" "$FW/cmf"
zstd -qdf /usr/lib/firmware/arm/mali/arch11.8/mali_csffw.bin.zst -o "$FW/arm/mali/arch11.8/mali_csffw.bin"
tar -xf "$TOP/vault/phone/vendor-files/vendor-firmware.tar" -O firmware/aw882xx_acf.bin > "$FW/cmf/aw882xx_acf.bin"

# The kernel tree is reused between builds.
if [ ! -d "$WORK/linux/.git" ]; then
    git clone --filter=blob:none https://github.com/MT6878-Mainline/linux.git "$WORK/linux"
fi
git -C "$WORK/linux" am --abort 2>/dev/null || true

BUSYBOX=$BUSYBOX FIRMWARE_DIR=$FW "$SRC/scripts/build-kernel.sh" "$WORK"

# Module tail: an erofs with lib/modules/<release>/, mounted by our init at
# /usr/lib/modules (phonewave's layout).
MODROOT=$WORK/modroot
rm -rf "$MODROOT"
make -C "$WORK/linux" O="$WORK/out" ARCH=arm64 LLVM=1 LOCALVERSION=+ \
    INSTALL_MOD_PATH="$MODROOT" INSTALL_MOD_STRIP=1 modules_install
rm -f "$MODROOT"/lib/modules/*/build
"$TOP/tools/build-connectivity.sh" "$MODROOT"

# Camera: cmf_cam_drv.ko (V4L2) and the sensor register tables, cut from
# Nothing's sensor drivers (GPL), loaded by the driver as cmf-cam/*.bin.
CAM=$TOP/out/camera
NM=$TOP/out/nothing-modules/mtkcam
rm -rf "$CAM" && mkdir -p "$CAM"
cp "$TOP"/devices/tetris/camera/{cmf_cam.c,seninf_stubs.c} "$CAM/"
ln -s "$NM/camsys/isp7sp/cam/mtk_csi_phy_3_1/mtk_cam-seninf-hw_phy_3_1.c" "$CAM/seninf_hw.c"
sed -e 's#\.\./\.\./\.\./out/#../#' -e 's/^obj-m := .*/obj-m := cmf_cam_drv.o/' \
    "$TOP/devices/tetris/camera/Kbuild" > "$CAM/Kbuild"
make -j"$(nproc)" -C "$WORK/linux" O="$WORK/out" ARCH=arm64 LLVM=1 LOCALVERSION=+ M="$CAM" modules
KREL=$(cat "$WORK/out/include/config/kernel.release")
install -D -m644 "$CAM/cmf_cam_drv.ko" "$MODROOT/lib/modules/$KREL/extra/cmf_cam_drv.ko"
llvm-objcopy --strip-debug "$MODROOT/lib/modules/$KREL/extra/cmf_cam_drv.ko"
"$WORK/out/scripts/sign-file" sha512 "$WORK/out/certs/signing_key.pem" "$WORK/out/certs/signing_key.x509" \
    "$MODROOT/lib/modules/$KREL/extra/cmf_cam_drv.ko"
# Haptics: Nothing's ICS RT6010 driver (GPL) at a pinned commit, with our
# changes for this kernel (devices/tetris/haptic/), and its config from the phone.
HAP=$TOP/out/haptic
HAPREV=957dac185efe46cbf6336b0fff9516d84c8cd78f
rm -rf "$HAP" && mkdir -p "$HAP"
for f in haptic_drv.c haptic_drv.h rt6010.c rt6010.h richtap_drv.c richtap_drv.h; do
    curl -sfL "https://raw.githubusercontent.com/NothingOSS/android_kernel_device_modules_6.1_nothing_mt6878/$HAPREV/drivers/misc/haptic/$f" -o "$HAP/$f"
done
sed -i 's/\r$//' "$HAP"/*
for p in "$TOP"/devices/tetris/haptic/*.patch; do patch -d "$HAP" -p1 --no-backup-if-mismatch < "$p"; done
# 7.4 dropped the legacy gpio_set_value_cansleep(); haptic_drv.c gets it on gpiod.
if ! grep -q 'gpio_set_value_cansleep' "$WORK/linux/include/linux/gpio/legacy.h" 2>/dev/null; then
    sed -i '0,/^#include/s//#include <linux\/gpio\/consumer.h>\n#define gpio_set_value_cansleep(g, v) gpiod_set_raw_value_cansleep(gpio_to_desc(g), v)\n#include/' "$HAP/haptic_drv.c"
fi
printf 'obj-m := haptic.o\nhaptic-y := haptic_drv.o rt6010.o richtap_drv.o\n' > "$HAP/Kbuild"
make -j"$(nproc)" -C "$WORK/linux" O="$WORK/out" ARCH=arm64 LLVM=1 LOCALVERSION=+ M="$HAP" modules
install -D -m644 "$HAP/haptic.ko" "$MODROOT/lib/modules/$KREL/extra/haptic.ko"
llvm-objcopy --strip-debug "$MODROOT/lib/modules/$KREL/extra/haptic.ko"
"$WORK/out/scripts/sign-file" sha512 "$WORK/out/certs/signing_key.pem" "$WORK/out/certs/signing_key.x509" \
    "$MODROOT/lib/modules/$KREL/extra/haptic.ko"
tar -xf "$TOP/vault/phone/vendor-files/vendor-firmware.tar" -O firmware/haptic_config.bin \
    > "$MODROOT/lib/modules/$KREL/firmware/haptic_config.bin"
# Temperature sensors (LVTS): MediaTek's driver from the same commit, with our
# changes (devices/tetris/lvts/). Its calibration is this phone's efuse, which
# reaches only Android (LK's atag,devinfo): taken from the saved LK DTB.
LVTS=$TOP/out/lvts
rm -rf "$LVTS" && mkdir -p "$LVTS"
for f in soc_temp_lvts.c soc_temp_lvts.h thermal_interface.h; do
    curl -sfL "https://raw.githubusercontent.com/NothingOSS/android_kernel_device_modules_6.1_nothing_mt6878/$HAPREV/drivers/thermal/mediatek/$f" -o "$LVTS/$f"
done
sed -i 's/\r$//' "$LVTS"/*
patch -d "$LVTS" -p1 --no-backup-if-mismatch < "$TOP/devices/tetris/lvts/0001-build-on-7.x.patch"
printf 'obj-m := cmf_lvts.o\ncmf_lvts-y := soc_temp_lvts.o\nccflags-y := -I$(srctree)/drivers/thermal\n' > "$LVTS/Kbuild"
make -j"$(nproc)" -C "$WORK/linux" O="$WORK/out" ARCH=arm64 LLVM=1 LOCALVERSION=+ M="$LVTS" modules
install -D -m644 "$LVTS/cmf_lvts.ko" "$MODROOT/lib/modules/$KREL/extra/cmf_lvts.ko"
llvm-objcopy --strip-debug "$MODROOT/lib/modules/$KREL/extra/cmf_lvts.ko"
"$WORK/out/scripts/sign-file" sha512 "$WORK/out/certs/signing_key.pem" "$WORK/out/certs/signing_key.x509" \
    "$MODROOT/lib/modules/$KREL/extra/cmf_lvts.ko"
mkdir -p "$MODROOT/lib/modules/$KREL/firmware/cmf-lvts"
python3 -I - "$TOP/vault/phone/lk.dtb" "$MODROOT/lib/modules/$KREL/firmware/cmf-lvts/efuse.bin" <<'EOF'
import struct, subprocess, sys
words = subprocess.run(["fdtget", "-tx", sys.argv[1], "/chosen", "atag,devinfo"],
                       capture_output=True, text=True, check=True).stdout.split()
raw = b"".join(struct.pack(">I", int(w, 16)) for w in words)
size = struct.unpack_from("<I", raw)[0]
data = raw[4:4 + 4 * size]
assert len(data) == 4 * size
# stock mt6878.dts: lvts_e_data1..4, read in this order
cells = ((0x1ac, 0x30), (0x140, 0x14), (0x310, 0xc), (0x2d8, 0x4))
open(sys.argv[2], "wb").write(b"".join(data[o:o + n] for o, n in cells))
EOF
# Fingerprint: the Trustonic Kinibi TEE (FF-A transport, then cmf-mainline's
# pinned Kinibi driver) and our Goodix sensor driver (devices/tetris/fingerprint/).
# The SPMC of this phone speaks FF-A 1.0: announced 1.2, it lists no partitions.
TEE=$TOP/out/tee
rm -rf "$TEE" && mkdir -p "$TEE/ffa" "$TEE/mc" "$TEE/gf"
cp "$WORK"/linux/drivers/firmware/arm_ffa/*.[ch] "$WORK/linux/drivers/firmware/arm_ffa/Makefile" "$TEE/ffa/"
sed -i 's/^#define FFA_DRIVER_VERSION\tFFA_VERSION_1_2$/#define FFA_DRIVER_VERSION\tFFA_VERSION_1_0/' "$TEE/ffa/driver.c"
grep -q "FFA_DRIVER_VERSION.FFA_VERSION_1_0" "$TEE/ffa/driver.c"
cp -a "$SRC/drivers-oot/kinibi-mobicore/." "$TEE/mc/"
# Linux 7.3 dropped task_euid(); task_cred_xxx() is what it expanded to, on 7.2 too.
sed -i 's/task_euid(task)/task_cred_xxx((task), euid)/' "$TEE/mc/session.c"
grep -q 'task_cred_xxx((task), euid)' "$TEE/mc/session.c"
cp "$TOP/devices/tetris/fingerprint/goodix_fp/goodix_fp.c" "$TEE/gf/"
echo 'obj-m := goodix_fp.o' > "$TEE/gf/Kbuild"
FFADEF="-DCONFIG_ARM_FFA_TRANSPORT_MODULE=1 -DCONFIG_ARM_FFA_SMCCC=1"
MK="make -j$(nproc) -C $WORK/linux O=$WORK/out ARCH=arm64 LLVM=1 LOCALVERSION=+"
$MK M="$TEE/ffa" CONFIG_ARM_FFA_TRANSPORT=m CONFIG_ARM_FFA_SMCCC=y KCFLAGS="$FFADEF" modules
$MK M="$TEE/mc" CONFIG_TRUSTONIC_TEE_SUPPORT=m GUD_ROOT_FOLDER="$TEE/mc" \
    KCFLAGS="$FFADEF -I$TEE/mc -I$TEE/mc/public -Wno-error" KBUILD_EXTRA_SYMBOLS="$TEE/ffa/Module.symvers" modules
$MK M="$TEE/gf" modules
for ko in ffa/ffa-core.ko ffa/ffa-module.ko mc/mcDrvModule-ffa.ko gf/goodix_fp.ko; do
    dst=$MODROOT/lib/modules/$KREL/extra/$(basename "$ko")
    install -D -m644 "$TEE/$ko" "$dst"
    llvm-objcopy --strip-debug "$dst"
    "$WORK/out/scripts/sign-file" sha512 "$WORK/out/certs/signing_key.pem" "$WORK/out/certs/signing_key.x509" "$dst"
done
depmod -b "$MODROOT" "$KREL"
T=$MODROOT/lib/modules/$KREL/firmware/cmf-cam
S=$NM/imgsensor/src-v4l2/common
mkdir -p "$T"
tables() { python3 "$TOP/devices/tetris/camera/sensor.py" tables "$@"; }
tables "$S/imx882_mipi_raw/imx882mipiraw_Sensor.c" "$T/imx882_init.bin" imx882_init_setting
tables "$S/imx882_mipi_raw/imx882mipiraw_Sensor.c" "$T/imx882_slim.bin" imx882_slim_video_setting
tables "$S/gc16b3c_mipi_raw/gc16b3_Sensor_setting.h" "$T/gc16b3_init.bin" gc16b3_init_setting
tables "$S/gc16b3c_mipi_raw/gc16b3_Sensor_setting.h" "$T/gc16b3_2304.bin" gc16b3_2304x1296_30fps_addr_data
# The device tail also goes next to the modules, as in phonewave's layout:
# services read it there (steinerd/top, the accelerometer's top axis).
REL=$(dirname "$MODROOT"/lib/modules/*/modules.dep)
cp -a "$TOP/devices/tetris/boot/tail/." "$REL/"
rm -f "$WORK/tail.erofs"
mkfs.erofs -T0 --all-root "$WORK/tail.erofs" "$MODROOT/lib/modules"

[ -s "$KEY" ] || openssl genrsa -out "$KEY" 2048
TOOLS=$WORK/aosp-tools
mkdir -p "$TOOLS"
ln -sf "$(command -v mkbootimg)" "$TOOLS/mkbootimg.py"
ln -sf "$(command -v avbtool)" "$TOOLS/avbtool.py"
python3 "$SRC/scripts/build-boot-image.py" --image "$WORK/out/arch/arm64/boot/Image" \
    --dtb "$WORK/out/cmf-phone-1.dtb" --key "$KEY" --aosp-tools "$TOOLS" --out "$OUT/boot.img"

# Append the tail behind the kernel (header v4, no ramdisk: 4 KiB header +
# kernel padded to 4 KiB), then sign again with the same properties.
props=$(avbtool info_image --image "$OUT/boot.img" | sed -n 's/^ *Prop: \(.*\) -> .\(.*\).$/\1:\2/p')
avbtool erase_footer --image "$OUT/boot.img"
python3 - "$OUT/boot.img" "$WORK/tail.erofs" <<'PY'
import struct, sys
img, tail = sys.argv[1], sys.argv[2]
b = open(img, "rb").read()
assert b[:8] == b"ANDROID!" and struct.unpack_from("<I", b, 40)[0] == 4, "not a v4 boot image"
kernel, ramdisk = struct.unpack_from("<II", b, 8)
off = 4096 + (kernel + 4095) // 4096 * 4096 + (ramdisk + 4095) // 4096 * 4096
assert len(b) <= off, (len(b), off)
t = open(tail, "rb").read()
assert t[1024:1028] == bytes.fromhex("e2e1f5e0"), "no erofs magic"
open(img, "wb").write(b.ljust(off, b"\0") + t)
print(f"tail at {off}, {len(t)} bytes")
PY
args=()
while IFS= read -r p; do args+=(--prop "$p"); done <<< "$props"
avbtool add_hash_footer --image "$OUT/boot.img" --partition_name boot \
    --partition_size $((64 * 1024 * 1024)) --key "$KEY" --algorithm SHA256_RSA2048 "${args[@]}"
avbtool info_image --image "$OUT/boot.img" | grep -E 'Image size|Prop'
(cd "$OUT" && sha256sum boot.img | tee SHA256SUMS)
