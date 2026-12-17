# Nothing CMF Phone 1 (tetris)

MediaTek Dimensity 7300 (MT6878), Mali-G615, 6.67" 1080x2400 120 Hz Samsung
AMOLED, 5000 mAh battery. The phone runs Arch Linux on linux-perpetua 7.3
from the shared image (`image/`) on `userdata`. `tetris` is A/B; Linux lives
on `boot_a`, the other slot keeps stock.

Working, seen on the phone: display, Panthor/PanVK GPU, FocalTech FT3519
touch, power and volume keys, Wi-Fi and Bluetooth (connsys, gen4m),
speaker (AW88261) and RichTap haptics, MT6375 battery gauge and charging,
cameras, IIO sensors, fingerprint (Goodix over the Trustonic TEE), Droidloom,
USB network and serial, s2idle sleep on battery. Partly working: the modem
(it starts, finds the SIM and signal; no calls or data yet), microphones,
GNSS. The draft and its test log live in
[cmf-denial](https://github.com/taynotfound/cmf-denial) until the pull
requests land.

## Boot image

LK jumps to the kernel with its own device tree, which a mainline kernel
cannot use. Today a small shim from
[cmf-mainline](https://github.com/rajmahavir/cmf-mainline) at the start of the
payload swaps in the kernel's DTB and copies LK's modem record and memory
reservations into it. Moving to perpetua's FDT handoff (`/chosen/fdt-handoff`
matching this LK's tree) is the open step, so there is no `boot/build-boot.sh`
here yet.

Because the shim swaps the device tree, LK's ramdisk never reaches Linux:
the shared early userspace (`image/init-boot --ramdisk`) is built into the
kernel as its initramfs. `boot_a` (64 MiB) holds an Android boot header v4
with no ramdisk, the kernel, and after it the erofs tail that `image/boot-tail`
lays out (modules, firmware, `phone.conf`, units). The early userspace finds
the tail by the running kernel's release, roots the first `userdata` that
holds a Phonewave root, and hands over to systemd.

`fastboot boot` is refused by this LK; every kernel test is a flash.

## Partitions

Only `boot_a` and `userdata` are written. Never write `lk`, `preloader_raw`,
`modem`, `nt_*`, `nvram`, `nvdata`, `nvcfg`, `protect1/2`, `persist`,
`seccfg` or the calibration partitions; the modem reads its calibration
from them. Back up every partition before the first flash.

## Installing

From LK's fastboot (orange-state warning, then the fastboot menu):

    fastboot flash boot_a boot.img
    fastboot flash userdata userdata.img

LK's `max-download-size` is 128 MiB, so `userdata.img` goes in sparse chunks
(about a minute). On a running system, `boot_a` can be written with `dd`
and the phone restarted.

## Recovery

Flash the backed-up stock `boot_a` from LK's fastboot. RAM pstore does not
survive a reset (LK clears it); the USB serial console (`ttyGS0`) from the
early userspace on is the way to see a boot.

## Known issues

- Sleep on battery averages about 100 mA over a night (510 wakes in 17 h).
- After a night asleep the USB network can stop passing frames until the
  gadget is unbound and bound again.
