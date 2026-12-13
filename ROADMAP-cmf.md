# What is left (`tetris`)

Written 2026-12-13 from `docs/RESEARCH-baseline.md`. Update the Score whenever a row changes. Credit only what was
seen working **under Denial on this phone**; built but untested counts as 0.

## Score so far

**45 % under Denial** (`tetris-0009`, 2026-12-13). Seen on the phone: boot from `boot_a`, root on `userdata`, Denial session and Settings, touch, battery level and charging, USB network and serial, Wi-Fi (scan 2.4 and 5 GHz, connect from Settings), Bluetooth (controller up at boot, scan; the user saw it work in Settings), speaker (44.1 kHz; 48 kHz stutters), screen rotation (steinerd). Partial: GPU (GLES 3.0, 3.2 fails; PanVK untested), display backlight untested, buttons untested.
The last column says where the reference port is, so it shows how much is "copy" and how much is "new".

## Score

| Area | Weight | Done | Reference (cmf-mainline, 2026-12-11) |
|---|---|---|---|
| Boot and startup | 6 | 6 | works: LK → shim → 7.2, `boot_a`, dual boot menu |
| CPU, memory, storage | 4 | 4 | works: UFS, microSD, root in a pinned file in `/data` |
| Display | 8 | 7 | works: mediatek-drm + DSI, backlight |
| GPU (Panthor, GLES + PanVK) | 6 | 3 | works: Panthor + Mesa 26.3, Phosh GLES2 |
| Denial shell and Settings | 6 | 5 | n/a (needs Vulkan for Settings) |
| Touch and buttons | 5 | 3 | works: FT3519, Power/Vol |
| Stability | 5 | 0 | rare reset after Power-key wake; cold boot can miss Wi-Fi/modem |
| Sleep and battery life | 7 | 0 | s2idle in progress |
| Battery and charging | 3 | 3 | works: MT6375 gauge, charging |
| Cellular data, calls, SMS | 14 | 0 | works: 5G/LTE data, VoLTE; SMS untested |
| Speaker and vibration | 3 | 2 | speaker works, vibration untested |
| Microphone, earpiece, headset | 4 | 0 | mics + call audio work, headset untested |
| Wi-Fi | 5 | 5 | works (vendor gen4m, out of tree) |
| Bluetooth | 4 | 3 | basic |
| Camera | 5 | 3 | front and rear photos through braun (V4L2 driver, CPU path); no GPU path, colour untuned, app untested |
| Sensors (rotation, light, proximity) | 3 | 2 | rotation seen right under Denial; automatic brightness seen working under Denial (user); proximity near/far seen in steinerd, not yet in a call |
| Location (GNSS) | 2 | 0 | missing (Titan 2 has it) |
| Fingerprint | 2 | 0 | missing (Titan 2 has a route) |
| Android apps (Droidloom) | 4 | 0 | n/a |
| USB to a computer (network, serial) | 2 | 2 | works: ACM serial |
| Official Denial image (perpetua + phonewave) | 2 | 0 | n/a |

Total weight 100.

## Order

1. Track A: cmf-mainline kernel + Arch Linux ARM + Denial → Boot, Display, GPU, Denial shell, Touch.
2. Wi-Fi, battery, audio under Denial.
3. Track B kernel in perpetua; same rows must stay green.
4. Modem under Denial (ModemManager vs phonewave's stack), then sleep.
5. Camera, GNSS, fingerprint: borrow from Titan 2.
