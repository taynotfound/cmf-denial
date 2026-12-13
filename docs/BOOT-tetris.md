# Booting tetris

Collected from cmf-mainline (`docs/guide/03-boot-image.md`, `docs/architecture.md`), titan2-docs
(`docs/lk-boot-requirements.md`, same SoC, different OEM LK) and perpetua (`devices/README`, `devices/boot/mediatek-lk`).
Items marked *Titan 2* are not yet confirmed on the CMF.

## Chain

Preloader → LK (stock, unlocked) → `boot_<slot>` (Android boot image **header v4**) → kernel.

- LK decompresses the kernel payload (gzip in cmf-mainline; perpetua's `mediatek-lk` writes legacy LZ4) and jumps
  to it with **LK's own DTB** in `x0`. A mainline kernel cannot use that DTB.
  - cmf-mainline: a 208-byte **shim** at the start of the payload swaps in an embedded DTB (at `+0x1000`), copies LK's
    modem record and reservations into it (helper at `+0x10000`), then jumps to the kernel at `+2 MiB`.
  - perpetua: no shim; the kernel's `ARM64_FDT_HANDOFF` recognises the bootloader tree from `/chosen/fdt-handoff` and
    carries over memory map, firmware reservations, ramdisk and board addresses.
- LK prepares and **starts the modem** itself; Linux's CCCI driver adopts it (`lk-owned`).
- `fastboot boot` is **rejected**. Every test is a flash.
- LK shows the orange-state warning ~5 s on an unlocked phone.
- *Titan 2:* `init_boot` must exist with the `ANDROID!` magic; leaving the stock one in place unpacks Android's
  first-stage `/init` over ours, so write an image with an empty cpio. Kernel load address `0x40000000`, decompressed
  kernel + BSS must end below `0x47c80000` (~124.5 MiB).
- *Titan 2:* LK's log of a failed boot survives in the `expdb` partition (plain text ring buffer); read it from
  Android or recovery. This is the main diagnostic when the kernel never starts. No accessible UART.
- RAM pstore does **not** survive resets on the CMF (LK clears it). Use the USB ACM console (`ttyGS0`) from the
  initramfs onwards, and stream logs off the phone.

## AVB

- cmf-mainline: `mkbootimg` (header v4) + `avbtool add_hash_footer` for the 64 MiB partition, signed with your own key
  (`~/cmf-avb.pem`). Accepted on an unlocked phone.
- perpetua's `mediatek-lk` asserts that KEY signed the template. For the CMF either sign the template ourselves first
  or add a mode that uses a new key. Decide when we write `devices/tetris/device`.

## Partitions to back up before anything

All of them, from Android (root) or recovery, off the phone. At minimum: `boot_a/b`, `init_boot_a/b`,
`vendor_boot_a/b`, `dtbo_a/b`, `vbmeta*`, `lk_a/b`, `preloader*`, `md1img_a/b`, `nvram`, `nvdata`, `nvcfg`,
`protect1/2`, `persist`, `seccfg`, `proinfo`, `expdb`. Never write the NV, protect, lk or preloader partitions.

## Recovery

- Stock images: flash the backed-up `boot_<slot>` (and `init_boot`, `vendor_boot` if written).
- cmf-mainline keeps Android bootable: optional 3-second menu in `boot_a` (Vol Down = Android), microSD root as rescue.
- Hard brick (only if lk/preloader were touched): MediaTek BROM tools on Windows. Don't get there.

## Decision needed

Slot layout. Option 1, cmf-mainline style: Linux in `boot_a`, Android kernel embedded for the boot menu.
Option 2, Denial style: Linux on `_b`, Android stays on `_a`, never switch slots. Record the choice in PORTING-cmf.md.
