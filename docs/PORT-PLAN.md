# Port plan

## Day 0: prepare (no flashing)

1. Note the phone's Nothing OS build (Settings → About) and RAM variant into PORTING-cmf.md.
2. Unlock the bootloader (Nothing's official `fastboot flashing unlock`; wipes data).
3. Root Android once (Magisk on the stock `init_boot`) only to dump partitions, or dump from a recovery.
   Back up everything listed in `docs/BOOT-tetris.md` into `vault/` (git-ignored) and off the phone.
4. Build host: `tools/fetch-references.sh`, then install `aarch64-linux-gnu` / LLVM, `mkbootimg`, `avbtool`, `dtc`,
   dt-schema.

## Track A: Denial on screen fast (target: 2–4 days)

Use cmf-mainline's kernel as it is and swap only the root filesystem.

1. Build cmf-mainline's kernel and boot image exactly as its guide says (steps 1–3), with its microSD root first
   (step 5) to confirm display, touch, USB serial on *this* phone. Log it as `tetris-0001`.
2. Make an Arch Linux ARM root (generic AArch64 tarball, verify the signature) on the microSD, instead of Ubuntu:
   - copy cmf-mainline's firmware/Wi-Fi module steps from `docs/guide/04-rootfs.md` and its systemd units in
     `rootfs/overlay` (adapt apt → pacman);
   - Mesa ≥ 26.3 (Arch Linux ARM `mesa` if new enough, else phonewave's `mesa-denial` recipe);
   - add the Denial Pacman repo and install `denial denial-flutter-engine` (ARM64 packages exist since 0.6.9).
3. Start the mobile session with a drop-in like tb373fu's:
   `DENIAL_RENDER_DEVICE=/dev/dri/renderD128` (panthor), `PAN_I_WANT_A_BROKEN_VULKAN_DRIVER=1`.
   Display device is `card0` = mediatek-drm.
4. Score: shell, touch, Wi-Fi, battery. Then try ModemManager + calls under Denial.

Alternative for step 2 if Arch is painful: keep cmf-mainline's Ubuntu 26.04 and install Denial from the APT repo
(validated on Ubuntu 24.04 / Debian 13; 26.04 is untested).

## Track B: tetris in linux-perpetua + phonewave (target: 1–3 weeks)

### Kernel (fork denialwm/linux-perpetua, branch `perpetua/v7.3`)

1. `tools/patch-coverage.sh refs/linux-perpetua refs/cmf-mainline` → list of files perpetua lacks.
2. Forward-port cmf-mainline 0001–0019 from 7.2 to 7.3 as separate commits, bindings first (perpetua's `devices/check`
   rejects nodes without bindings). Prefer perpetua's existing drivers where they overlap (mtk_ccci, mt6375, consys).
3. `arch/arm64/configs/mt6878.config`: SoC drivers that must be built in (clocks, pmdomain, SMI, SPMI/PMIF, UFS,
   USB PHY, panthor, mediatek-drm, DSI PHY). Start from cmf's `config-7.2.0-cmf` minus what `mediatek.config` gives.
4. `arch/arm64/boot/dts/mediatek/mt6878.dtsi` + `mt6878-nothing-tetris.dts` from cmf's `mt6878-cmf-phone-1.dts`,
   plus a `/chosen/fdt-handoff` node that matches the CMF's LK tree (dump LK's tree from Android's
   `/sys/firmware/fdt`).
5. `devices/tetris/device` and `kernel.config` (drafts in this repo, `devices/tetris/`).
6. `devices/check tetris ../build-tetris` until clean; build `Image`; pack with `devices/boot/mediatek-lk`.
7. Boot ladder, one flash each: kernel + RAM rescue with USB SSH → display → touch → GPU → storage root → Denial.

### Userspace (fork denialwm/phonewave)

1. `devices/tetris/device.toml` (draft here).
2. `devices/tetris/boot/build-boot.sh` modelled on `tb373fu` (mediatek-lk + erofs tail).
3. Tail: Mali CSF firmware, Wi-Fi NVRAM/firmware via phonewave's `stock-firmware` helper (from the phone's own
   `vendor`/`nvdata`, never committed), `denial.service.d/tetris.conf`.
4. Modem: compare phonewave `mtk-ccci-fsd` with cmf-mainline's `cmf-modem-start` and Titan 2's `t2-modem`; Denial
   phones use `dmail`/ModemManager, decide which.
5. `README.md` for the device (slots, partitions, recovery), like `tb373fu/README.md`.

## Track C: upstream

Open a PR on linux-perpetua (kernel) and phonewave (device) once track B boots Denial with display, touch, GPU,
Wi-Fi and charging. Credit cmf-mainline, MT6878-Mainline and Serlk in the commit messages. Ask Doctor Logix to add
the CMF to the Install table.
