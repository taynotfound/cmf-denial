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
| Stability | 5 | 2 | CPU thermal throttling seen under load; rare reset after Power-key wake; cold boot can miss Wi-Fi/modem |
| Sleep and battery life | 7 | 0 | s2idle in progress |
| Battery and charging | 3 | 3 | works: MT6375 gauge, charging |
| Cellular data, calls, SMS | 14 | 0 | works: 5G/LTE data, VoLTE; SMS untested |
| Speaker and vibration | 3 | 2 | speaker works; vibration driver and hapticd run (chip reports playing), not yet felt |
| Microphone, earpiece, headset | 4 | 0 | mics + call audio work, headset untested |
| Wi-Fi | 5 | 5 | works (vendor gen4m, out of tree) |
| Bluetooth | 4 | 4 | earbuds: A2DP music and HFP calls (mic through BTCVSD + cmf-btsco) seen working |
| Camera | 5 | 3 | front and rear photos through braun (V4L2 driver, CPU path), stock colour (locus, matrices); no lens shading, no GPU path, rotation and app unchecked |
| Sensors (rotation, light, proximity) | 3 | 2 | rotation seen right under Denial; automatic brightness seen working under Denial (user); proximity near/far seen in steinerd, not yet in a call |
| Location (GNSS) | 2 | 0 | missing (Titan 2 has it) |
| Fingerprint | 2 | 2 | missing (Titan 2 has a route) |
| Android apps (Droidloom) | 4 | 3 | n/a |
| USB to a computer (network, serial) | 2 | 2 | works: ACM serial |
| Official Denial image (perpetua + phonewave) | 2 | 0 | n/a |

Total weight 100.

## Order

1. Track A: cmf-mainline kernel + Arch Linux ARM + Denial → Boot, Display, GPU, Denial shell, Touch.
2. Wi-Fi, battery, audio under Denial.
3. Track B kernel in perpetua; same rows must stay green.
4. Modem under Denial (ModemManager vs phonewave's stack), then sleep.
5. Camera, GNSS, fingerprint: borrow from Titan 2.

## Plan (2026-12-13, after the camera driver)

Goal from the user: a phone that works like a phone, every feature, nothing for show. The user is away and
cannot test, so every item below must be checked by the agent on the phone (SSH, screenshots, input injection)
before it is scored. Ordered by what blocks most.

### Fix first (broken or regressed)

1. ~~**Wi-Fi regressed on `tetris-0016`.**~~ Done in `tetris-0017` (stale vendor objects; the connectivity build now
   cleans when the kernel config changes). Bluetooth broke the same way and is fixed in `tetris-0018`.
   Was: `conninfra` oopses in probe on every boot (`string+0xb8`, right after
   "failed to parse 'coex_wmt_epa_elna'"). Worked on `tetris-0009`. Find what 0016 changed (CMA, media config,
   rebuilt modules) and fix; Discord, updates and screenshots-by-network all need it.
2. **Camera GPU path.** braun segfaults importing CAMSV buffers into Vulkan; `BRAUN_CPU=1` is the workaround.
3. ~~**Camera in the build.**~~ Done in `tetris-0017`: the module and tables come from `tools/build-kernel.sh`,
   the profiles from the rootfs overlay. braun's patched binary is still installed by hand. Was: `cmf_cam_drv.ko`, sensor tables and braun profiles are copied by hand. Build them with
   the kernel, load the module at boot, extract the tables from the phone's vendor files at build time.
4. **GLES 3.2** fails (3.0 works); PanVK untested. Needed for some apps and for braun's GPU path.
4b. **Camera tuning.** Calibration files (`braun/<id>.toml` in the boot tail) for both sensors: illuminant
   locus, colour matrices, lens shading, rotation. Rear photos come out magenta. Source: the sensor OTP or the
   stock tuning.

### Add (missing features the user named)

5. ~~**Screen access for the agent.**~~ Done: `cmf-vnc` on 10.77.71.2:5900, taps work. Was: `grim` is on the phone (deniald speaks wlr-screencopy). Add a small VNC
   server (RFB over the USB network, frames from screencopy, touch through uinput) so the screen can be seen and
   driven without the user; also used for screenshots.
6. **Audio for calls and VoIP** (Discord etc.): microphone capture, earpiece routing, speaker 48 kHz stutter,
   echo cancellation in PipeWire. Discord itself needs Android apps (Droidloom) or a browser; check which runs.
7. **Vibration.** ICS RT6010 on I2C0 0x5f, Nothing's driver ported (`tetris-0022`), hapticd drives it.
   Left: someone feels it; Denial's taps and ring/unlock patterns. Before that, stock DT has `haptic_f0=2338` on the command line.
   phonewave has `hapticd`. Find the IC, bring up the driver, check feedback on touch and on calls.
8. ~~**Ringtone, notification and unlock settings, touch sounds.**~~ Done in `tetris-0023`: ringtone (picked and
   previewed; plays on a call through patched calls-manager, untested without a modem), call vibration, touch sounds.
   Was: **Ringtone, notification and unlock settings, touch sounds.** Check what Denial Settings offers on this phone;
   wire the sound theme and haptics events to the hardware that works.
9. **Fingerprint.** Goodix optical in-display sensor behind Trustonic Kinibi (the `fpc*` pin names are leftovers).
   Status (`tetris-0037`): a finger enrolls from Denial Settings through fprintd, `cmf-fp-worker` and the stock HAL;
   the lock PIN is in Kinibi's Gatekeeper. Unlock works on `tetris-0038` with a 270 px target: "better, still a
   little slow, but good enough" (user). Later: speed (a resident worker that keeps the HAL loaded), HBM and dimming.
10. **GNSS.** MT6878 GPS is in connsys (`conn_gps_base` in the stock DT); needs the connectivity GPS driver and a
    location daemon. Depends on item 1. Status (`tetris-0033`): driver, `mnld`, NMEA and GeoClue run from boot; no
    satellites seen yet (indoors only). Score stays 0 until a fix is seen.
11. ~~**Credits.**~~ Done in `tetris-0023` ("This phone" in About Denial). Was: About page in Settings: name the person who tested and drove this port.
12. **Look and feel.** A finished theme (wallpaper, accent, icons, lock screen) that looks native, not a demo;
    then a set of screenshots of real use.
    Includes our own on-screen keyboard: Denial's fcitx keyboard is poor on this phone (user, 2026-12-14). Built when
    only polish is left.

13. **Done in `tetris-0030`: CPU thermal (LVTS) for MT6878.** No CPU thermal zone, so nothing throttles the CPUs. The resets under load were protected memory instead (fixed in `tetris-0025`). Nothing's `soc_temp_lvts.c` has the MT6878 tables.

### Later

- Cellular (no SIM at hand), sleep and battery life, stability runs, Track B kernel (perpetua), official image.
