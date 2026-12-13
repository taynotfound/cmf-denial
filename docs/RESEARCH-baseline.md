# Research baseline (2026-12-13)

What already exists for the CMF Phone 1 and for Denial Mobile, and what it means for this port.
Everything below was read from the sources on 2026-12-13; commits are pinned in the table at the end
(`tools/fetch-references.sh` clones exactly those).

## 1. How Denial Mobile supports a phone

- Denial Mobile ships one shared image (Arch Linux ARM + Denial + phone apps + Droidloom) and a per-device boot
  image. Install = flash the device's `boot.img` (+ `init_boot` where supported), boot into the install screen,
  `fastboot flash userdata userdata.img` (manual: Install on a phone).
- The kernel for every device is **linux-perpetua**, a mainline tree (`perpetua/v7.3`), not a downstream Android
  kernel. "Denial doesn't need a port per device, only a working Linux kernel" (denialwm.org/mobile).
- A perpetua device is `devices/<codename>/device` (name, vendor, soc, boot chain) + `kernel.config` + a DTS in
  `arch/arm64/boot/dts`. The DTB is **built into the kernel**; the kernel swaps the bootloader's DTB for its own
  (`ARM64_FDT_HANDOFF`, matched through `/chosen/fdt-handoff`). `devices/check` validates a device entry.
- Config is merged: `defconfig` → `mobile.config` → `mediatek.config` → `<soc>.config` → device `kernel.config`.
- Boot chains available in perpetua: `android-gki`, `android-legacy`, `android-v2`, **`mediatek-lk`**
  ("MediaTek's LK bootloader with Android 13 and later: a version 4 boot image with only the kernel, as legacy LZ4",
  re-signed with the key that signed the template).
- **phonewave** holds the userspace side: `devices/<codename>/device.toml` (hardware facts, only that is required
  for a new device), `rootfs/` (udev rules, units), `boot/build-boot.sh` (packs a perpetua release with the shared
  early userspace and an erofs "tail" of modules + firmware), and `README.md` (slots, partitions, recovery).
- Denial's compositor renders with **GLES** (Impeller GLES, smithay `GlesRenderer`); Settings/Welcome (GPUI) and
  wallpaper-depth need **Vulkan**.

## 2. Denial already runs on this GPU family

- **tb373fu** (Lenovo Idea Tab Pro, MT6897 / Dimensity 8300, **Mali-G615**) is perpetua's first MediaTek device and
  uses boot chain `mediatek-lk`. Its DTS has `compatible = "mediatek,mt6897-mali", "arm,mali-valhall-csf"` with a
  GPUEB-mailbox `gpufreq` power controller, firmware `arm/mali/arch11.8/mali_csffw.bin`.
- Denial on tb373fu runs with `DENIAL_RENDER_DEVICE=/dev/dri/renderD128` and `PAN_I_WANT_A_BROKEN_VULKAN_DRIVER=1`
  (PanVK) in a `denial.service.d` drop-in.
- Other MediaTek devices in perpetua: `pissarro` (Redmi Note 11 Pro+, MT6877, boot `android-v2`, has CCCI modem,
  consys Wi-Fi/BT, Beanpod TEE) and `ivan` (OnePlus Nord CE 2, MT6877).
- phonewave has `mtk-ccci-fsd` (MediaTek modem NVRAM proxy) and a `stock-firmware` early-userspace helper that
  mounts the phone's own `vendor` read-only for firmware. Shared image uses `mesa-denial` (Mesa main).

**MT6878 in perpetua today:** only the pinctrl driver and `mt6878-pinfunc.h`. No clocks, power domains, display,
GPU node, audio or DTS. That is the gap.

## 3. Mainline Linux on the CMF Phone 1 already works

### rajmahavir/cmf-mainline (the main source)

Linux 7.2 + Ubuntu 26.04 + Phosh, "used day to day on one device" (status 2026-12-11):

| Works | Not yet |
|---|---|
| Display 1080×2400 AMOLED (mediatek-drm, DSI, Samsung s6e8fc3x02), backlight | Rear cameras |
| GPU Mali-G615 MC2: **Panthor** built in + Mesa 26.3, Phosh GLES2 | Fingerprint, NFC, GNSS |
| Touch FocalTech FT3519, Power/Vol keys | Vibration (not tested), USB host |
| UFS, microSD, root as dm-linear over a pinned file in Android `/data` | Suspend still in progress |
| Wi-Fi 6 + BT 5.3 (vendor gen4m modules, out of tree) | |
| 5G/LTE data (CCCI + ModemManager `mtk-ccci` plugin), VoLTE calls | |
| Audio: AW88261 amp, mics, call audio | |
| Battery (MT6375 fuel gauge), charging, RTC (MT6685) | |
| Accelerometer + light (SCP sensors), front camera experimental | |

Kernel: 19 patches against MT6878-Mainline/linux `12f2e9f04` (`postmarketOS/v7.2`), config `config-7.2.0-cmf`,
DTS `mt6878-cmf-phone-1.dts`. Boot: stock LK → **shim** (replaces LK's DTB with an embedded one, copies LK's modem
record into it) → kernel. Only `boot_a` is flashed; `fastboot boot` is rejected; image is header v4 + AVB hash footer
signed with your own key. Known issues: cold boot sometimes without Wi-Fi/modem, rare reset after Power-key wake,
pstore does not survive resets (LK clears it).

### Others

- **postmarketOS** (`device-nothing-tetris`, kernel `linux-postmarketos-mediatek-mt6878`, maintainer BotchedRPR,
  category testing). The wiki redirects to wiki.nura.eco (pmOS rename to Nura).
- **xxxvik-xakerxxx/nothing-tetris-pmaports**: pmOS overlay, Linux 6.18 + Phosh, software rendering only, no cellular;
  lots of validation scripts (`check-panthor-*`, `check-mt6878-*`) worth reading.
- **MT6878-Mainline** org: the mainline kernel base, **u-boot** for MT6878, edk2, TF-A, and **lplk** (patches the
  stock LK via the "fenrir" exploit; replaces the bootloader, Windows needed to unbrick).
- **Serlk/titan2-*** (Unihertz Titan 2, same MT6878): Linux 7.2, the CCCI modem + ModemManager plugin, audio, deep
  s2idle, cameras, GNSS, fingerprint, sensors. `titan2-docs/docs/lk-boot-requirements.md` is a full spec of what
  MT6878 LK expects (header v4, `vendor_boot`, empty `init_boot` cpio, load address `0x40000000`, `expdb` keeps LK's
  log of a failed boot). States GPU acceleration needs Mesa 26.3+ (first Mesa with this GPU).
- Nothing published the MT6878 GPL kernel sources (Nothing OS), and there are community Android trees
  (github.com/CMF-Phone-1, LineageOS 24 manifests by Mu0810).

## 4. What this means

1. **The kernel work is a forward-port, not bring-up.** cmf-mainline's patches add exactly what perpetua is missing
   (MT6878 clocks, power domains, SMI, mmsys, DSI PHY, display, keys, battery, CCCI glue, audio, RTC, sensors).
   perpetua already has the shared pieces: Panthor, the GPUEB mailbox, MT6363 regulator, `mtk-pmic-keys`,
   MT6375 MFD/charger/TCPC, AW88261 codec, an in-tree `mtk_ccci`, `mtk-consys`. Run `tools/patch-coverage.sh`.
2. **The GPU risk is mostly gone.** Panthor + Mesa ≥ 26.3 drives this exact GPU (G615 MC2) on this exact phone,
   and Denial already composes on a G615 under perpetua.
3. **Boot differs in one place.** cmf-mainline uses its own DTB shim; perpetua uses kernel-side FDT handoff. For
   track B, write the tetris `/chosen/fdt-handoff` description and drop the shim; keep the shim's modem-record copy
   in mind (CCCI adoption needs LK's modem reservations).
4. **Wi-Fi is the messiest part.** cmf-mainline carries MediaTek's gen4m driver out of tree (patches against
   Nothing's `kernel_device_modules-6.1`), while perpetua's MediaTek devices use in-tree `mtk-consys` + `mt7921`.
   Whether MT6878's connsys (CONNAC 2) fits `mt7921` is an open question.
5. **Userspace:** Denial publishes ARM64 packages in its Pacman/APT/DNF repositories since 0.6.9 (the
   DISTRIBUTION_SUPPORT doc still says ARM64 has no binaries; the changelog is newer). Mesa must be ≥ 26.3 for the
   G615: use phonewave's `mesa-denial` or check Arch Linux ARM's version.

### Patch coverage (tools/patch-coverage.sh, perpetua 0c4e7e76fc3d vs cmf-mainline 7cba92cd4b94)

Across cmf-mainline's 19 patches there are 156 file changes (a file changed by two patches counts twice): 79 are to files perpetua already has, and 77 create files perpetua lacks.
Most of the new files are audio (13, `sound/soc/mediatek/mt6878`), modem (12, cmf's own `mtk_ccci` files, which differ
from perpetua's `mtk_ccci` implementation), bindings (10), display (8) and clocks (8). The rest are small: pmdomain,
SMI, DSI PHY, keys, battery, RTC, SCP sensors, one regulator. Order to port: clocks/pmdomain/SMI/bindings → display
+ DSI PHY + panel → keys/touch → battery → audio → modem (merge with perpetua's driver) → sensors.

## 5. Open questions

- Does LK on Nothing OS 3.x/4.x/Android 16 firmware behave like the Titan 2 spec? (cmf-mainline's reference phone has
  LK from an Android 16 Nothing OS build.) Which firmware is on Tay's phone?
- AVB: is a self-generated key enough on an unlocked CMF (cmf-mainline says yes), and does perpetua's `mediatek-lk`
  tool need to be told to sign with a new key instead of the template's?
- Slot: Linux on `boot_a` (cmf-mainline) or on `_b` (Denial convention, keeps Android on `_a`)?
- Wi-Fi: in-tree `mt7921`/consys vs vendor gen4m.
- Mali CSF firmware: cmf-mainline builds in `arm/mali/arch11.8/mali_csffw.bin`, the same file tb373fu loads, so the
  firmware matches. Open: keep it built in (`CONFIG_EXTRA_FIRMWARE`) or ship it in the phonewave tail like tb373fu.
- cmf-mainline has `CONFIG_DRM_CMF_LK_HANDOFF` (display handoff from LK). Check how it interacts with perpetua's
  FDT handoff.

## Pinned references

| Repo | Branch | Commit | Date |
|---|---|---|---|
| denialwm/denial | main | b71fe87a53f8 | 2026-12-12 |
| denialwm/linux-perpetua | perpetua/v7.3 | 0c4e7e76fc3d | 2026-12-12 |
| denialwm/phonewave | main | 7fc169f5ae50 | 2026-12-12 |
| rajmahavir/cmf-mainline | main | 7cba92cd4b94 | 2026-12-11 |
| MT6878-Mainline/linux | postmarketOS/v7.2 | 12f2e9f040d0 | |
| xxxvik-xakerxxx/nothing-tetris-pmaports | main | a8e7b4fe46df | 2026-10-14 |
| Serlk/titan2-tools | main | d3f83853e8f0 | 2026-11-27 |
| Serlk/titan2-docs | main | c5efd47f5de3 | 2026-11-27 |
| MT6878-Mainline/lplk | main | b3d705d4e39a | 2025-09-06 |

Web: denialwm.org/mobile, manual.denialwm.org/docs/install-on-a-phone, wiki.postmarketos.org (CMF Phone 1, MT6878).
