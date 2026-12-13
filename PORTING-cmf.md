# Porting log (`tetris`)

## Phone

| | |
|---|---|
| Model | Nothing CMF Phone 1, A015, codename `tetris` |
| SoC | MediaTek MT6878 (Dimensity 7300), Mali-G615 MC2 |
| RAM / storage | 8 GB / 128 GB (MemTotal 7624588 kB, /data 108G) |
| Firmware | Runs Matrixx 14.0 (Android 14, LineageOS-based, `lineage_tetris`, user build). Vendor firmware from Nothing OS `UP1A.231005.007` / `2412042338` |
| Bootloader | Unlocked: `fastboot getvar unlocked` = `yes`, `secure` = `no`, product `k6878v1_64`, boot_a 64 MiB. Android props say `locked`/`green` (spoofed by the ROM) |
| Slot for Linux | `boot_a`, active slot `a`. User decision 2026-12-13: Linux replaces Android (Matrixx), no dual boot |
| Backups | None, by user decision 2026-12-13. Kept in `vault/phone/`: LK's DTB (`lk.dtb` from `/sys/firmware/fdt`), `/vendor/firmware` tar, Wi-Fi NVRAM. Matrixx restore = reflash its release zip |

## Current state

`tetris-0001` (cmf-mainline `stage95e` prebuilt) is flashed to `boot_a` and boots: the Linux USB gadget appears.
Matrixx no longer boots. No root filesystem yet, so the phone sits in cmf-mainline's initramfs rescue shell.

Partition names differ from the lists in `docs/BOOT-tetris.md`: modem is `modem_a/b` (no `md1img`), preloader is
`preloader_raw_a/b`, and there are Nothing partitions `nt_kmsg`, `nt_log`, `nt_reserve1/2`, `nt_uefi`. Treat `modem_*`
and `nt_*` like `md1img`: never write. No Magisk. `adb root` answers "ADB Root access is disabled by system setting"; Developer options → Rooted debugging enables it (works, uid 0).

**Next step:** read the rescue shell on `/dev/ttyACM0` (host user needs access: `uucp` group or an ACL) and record
`uname -a`, RAM size and `cmf,lk-memory`. Then the root filesystem: plan is ext4 straight on `userdata`, flashed as a
sparse image from fastboot (wipes Android's data, confirm first).

## Log

### 2026-12-13: first boot (`tetris-0001`)

- `fastboot getvar`: `unlocked: yes`, `secure: no`, `current-slot: a`, `is-userspace: no`, product `k6878v1_64`.
- Before flashing, copied from Matrixx (root via Rooted debugging) into `vault/phone/`: LK's DTB, `/vendor/firmware`
  tar, `nvdata/APCFG/APRDEB/WIFI`. No partition backups (user decision).
- Downloaded cmf-mainline release `stage95e` `boot.img`; SHA-256 matches the release notes.
- `fastboot flash boot_a` OK, `fastboot reboot`. Seen on the host: MediaTek preloader (`0e8d:2000`) at power-on, then
  ~20 s later `1d6b:0104` "Multifunction Composite Gadget" with `/dev/ttyACM0`. So LK accepted the image and the
  kernel reached cmf-mainline's initramfs (that gadget is set up there).
- Screen (photo by the user): 8 boot penguins, fbcon on `mediatekdrmfb`, `panthor ... Mali-G615 id 0xa8a3`, CSF FW
  interface v2.8.0 loaded, `[drm] Initialized panthor 1.0.0`, `FocalTech FT3519` input, ALSA card `CMF Phone 1`,
  banner `NOTHING CMF PHONE 1 - MAINLINE 7.2 (v9)`, `Linux (none) 7.2.0-cmf-wifi-pmic+ #3 SMP PREEMPT Fri Nov 27
  10:12:18 UTC 2026 aarch64`, then `CMF autostart failed with status 1` at 30.7 s (expected: no microSD root).
  `mtk-msdc 11240000.mmc ... host->error=0x2` lines = empty card slot. Drivers probed only; nothing used yet.

### 2026-12-13: research baseline

- Found that the CMF already has a daily-usable mainline port (rajmahavir/cmf-mainline, Linux 7.2, Phosh) with GPU,
  Wi-Fi, BT, 5G, VoLTE, audio working. Denial Mobile runs on mainline kernels (linux-perpetua v7.3) and already on a
  Mali-G615 (tb373fu, MT6897, boot chain `mediatek-lk`).
- perpetua has only pinctrl for MT6878. The port is a forward-port of cmf-mainline's 19 patches + a tetris DTS with an
  fdt-handoff node. See `docs/RESEARCH-baseline.md`, `docs/PORT-PLAN.md`.
- Repo created with drafts of `devices/tetris/` for perpetua and phonewave.

## Test images

| Image | Date | Kernel / source | Flashed to | Result |
|---|---|---|---|---|
| — | | | | |
