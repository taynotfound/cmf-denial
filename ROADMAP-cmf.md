# What is left (`tetris`)

Written 2026-12-13 from `docs/RESEARCH-baseline.md`. Update the Score whenever a row changes. Credit only what was
seen working **under Denial on this phone**; built but untested counts as 0.

## Score so far

**57 % under Denial** (`tetris-0044`, 2026-12-14). Most of what is open: cellular (14), sleep (7), call audio (4).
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
| Camera | 5 | 4 | rear and front photos in Denial's camera app through braun (V4L2 driver, CPU path); colour from the stock tuning ("Colors are okay", user); tap to focus near and far ("Both sharp", user) in the factory focus range; no lens shading, no GPU path, no automatic refocus, dim photos 0.6 EV under |
| Sensors (rotation, light, proximity) | 3 | 2 | rotation seen right under Denial; automatic brightness seen working under Denial (user); proximity near/far seen in steinerd, not yet in a call |
| Location (GNSS) | 2 | 0 | missing (Titan 2 has it) |
| Fingerprint | 2 | 2 | missing (Titan 2 has a route) |
| Android apps (Droidloom) | 4 | 3 | n/a |
| USB to a computer (network, serial) | 2 | 2 | works: ACM serial |
| Official Denial image (perpetua + phonewave) | 2 | 0 | n/a |

Total weight 100.

## Plan (2026-12-14)

Goal from the user: a phone that works on its own, every feature, nothing for show. 43 points are open. The phases
are ordered by what they unblock and what they are worth; within a phase, the top item first. Each item says what is
seen now, what is missing and how it is checked. Guesses are marked.

### Needs from the user

- **A SIM card in the phone.** Cellular is 14 of the 43 open points, and the earpiece, call audio and proximity in a
  call wait on it. Also: which carrier, and whether the plan has VoLTE.
- **A decision on the modem's NVRAM.** The modem keeps its settings through a userspace proxy (`ccci_fsd`; phonewave
  has `mtk-ccci-fsd`) that writes files on `nvdata`/`nvcfg`. AGENTS.md says never touch those. Either it writes there,
  as stock Android does, or it gets a copy in `/data`. Guess: with a copy the modem runs the same, and `nvdata` stays
  as Nothing OS left it.
- **A few minutes by hand:** feel the vibration (a tap in Denial, a ringtone preview); press Vol+, Vol- and Power in
  Denial; put the phone by a window or outside for 15 minutes with Location on. Worth up to 3 points (vibration,
  buttons, GNSS fix) for no code.
- **OK to delete** the bring-up leftovers in the phone's `/var/tmp` (about 130 MB: fingerprint HAL logs, test
  modules, the Aurora APK). The fingerprint logs may hold enrollment data.

### Phase 1: safety and small fixes (no user needed)

1. **Battery temperature.** The gauge reports none (healthd `t=0.0`), so charging runs without JEITA limits (stock
   lowers voltage and current when the battery is cold or hot). Find the NTC channel (MT6375 or the PMIC AUXADC),
   report `temp`, apply the limits. Check: the reading follows a warm phone; the limits show in the charger registers.
2. **`slot-success.service` fails on every boot** ("Cannot tell which slot is running"): our boot passes no slot. Tell
   it the slot, or drop the unit, since Linux only boots from `boot_a`. Check: no failed units after boot.
3. **USB PHY warning at boot:** `mtk_phy_power_on` queues delayed work before it is initialised (WARNING in
   `__queue_delayed_work`, from `mtu3_probe`). Fix in the PHY driver.
4. **braun from the build.** Its patches (0001-0003) are in the repo, the binary is installed by hand. Build it in
   `tools/build-apps.sh` and ship it with the rootfs.
5. **`geoclue-demo-agent` autostart fails** in the user session. Harmless; mask it, Denial asks GeoClue itself.

### Phase 2: cellular, calls and SMS (14, plus 4 call audio, 1 proximity)

Seen now: `CONFIG_MTK_CCCI=y` and the `mtk-ccci-md` driver are there, but the device tree node `mddriver@d180000`
says `status = "fail"`, so nothing binds: no `/dev/ccci*`, no ccmni interface, no ModemManager. Reference:
cmf-mainline has 5G/LTE data and VoLTE; Titan 2 (same SoC) has CCCI and a ModemManager `mtk-ccci` plugin.

1. **Why "fail".** Find who writes it (LK when it has not loaded the modem image, or the shim) and what it needs
   (LK's modem reservations, which the shim copies). Compare with cmf-mainline's boot and DT. Check: the node is
   `okay`, the ccci devices appear, the modem reports booted.
2. **NVRAM proxy** as the user decides, and the other modem init daemons the reference runs.
3. **Data.** ModemManager with the `mtk-ccci` plugin, NetworkManager for the connection. Check: registered on the
   network, a page loads with Wi-Fi off.
4. **Calls.** Denial's calls (calls-manager, patched in `tetris-0023`) through ModemManager. Call audio: the modem's
   voice PCM to the earpiece and from the main mic, speakerphone, earbuds in HFP during a call. The phone has no jack;
   a USB-C headset needs host mode, not tried. Check: a call to another phone both ways, each side hears the other,
   the screen blanks at the ear.
5. **SMS** send and receive. **VoLTE** (IMS) last; guess: the hardest part.

### Phase 3: sleep and battery life (7)

Seen: only `s2idle` is offered, and `suspend_stats` counts 0 successes: the phone never sleeps.

1. Suspend after Denial's screen-off timeout; wake on Power, RTC alarms, the modem (call, SMS), Bluetooth. The
   reference has a rare reset after a Power-key wake; watch for it.
2. Measure the drain over a night with the screen off (gauge current), then per wake source.
3. After phase 2, so that a call wakes the phone.

### Phase 4: stability (3)

1. A 24-hour run of normal use: no reset, no hung session, Wi-Fi and Bluetooth still up. The reference sometimes
   misses Wi-Fi or the modem on a cold boot.
2. Known: Denial freezes on the saturation slider (set aside by the user); restarting `denial.service` during a
   fingerprint verify leaves fprintd claimed (boot instead); Droidloom's shutdown can stall.

### Phase 5: GPU (3)

GLES 3.2 fails (3.0 works), PanVK is untested. Some Android apps need them, and braun's GPU path (it segfaults
importing CAMSV buffers into Vulkan; `BRAUN_CPU=1` for now). Check: a GLES 3.2 and a Vulkan test program, braun
without `BRAUN_CPU`.

### Phase 6: camera, the rest (1)

1. **Automatic refocus** never fired in the user's test; only taps swept. Guess: the watch's 10 % frame-to-frame
   stillness test fails on noisy dim frames. Log its scores while the phone moves.
2. **Close range:** the test's sweeps landed at 424-451, the macro code is 758. Try an object at 10 cm.
3. **Lens shading**, from the module EEPROM (a table from 0x80) or the stock tuning.
4. **Dim light:** frames longer than 33 ms (15 fps) once gain is full; photos are 0.6 EV under now.
5. Front camera colour after the RGGB change; video recording (not tried).

### Phase 7: polish (the user's list)

1. **Look and feel:** theme, wallpaper, accent, icons, lock screen that look native, not a demo; then screenshots of
   real use (`cmf-vnc` can take them).
2. **Our own on-screen keyboard;** fcitx's is poor on this phone (user).
3. **Fingerprint speed:** a resident worker that keeps the HAL loaded; HBM and dimming around the touch.
4. **Droidloom:** no Cut/Copy/Paste toolbar on long-press (its SystemUI lacks the selection toolbar service).
5. **Display (7 of 8)** runs at 120 Hz; what the last point needs is not written down. Check brightness outdoors and
   HBM outside fingerprint use.
6. **Denial (5 of 6):** the saturation freeze above; Settings pages not yet gone through one by one.

### Phase 8: Track B and the official image (2)

Perpetua kernel and an official Denial image (perpetua + phonewave), once everything on mainline is done (user,
2026-12-14). A written install path for other owners of the phone belongs here.

### Done (details in `PORTING-cmf.md`)

Wi-Fi and Bluetooth regressions (`tetris-0017`, `0018`), camera in the build (`tetris-0017`), screen access for the
agent (`cmf-vnc`), ringtone, call vibration and touch sounds (`tetris-0023`), credits, CPU thermal (`tetris-0030`),
fingerprint unlock (`tetris-0038`), earbuds with music and calls (`tetris-0041`), camera colour and autofocus
(`tetris-0044`).
