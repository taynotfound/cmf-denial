# What is left (`tetris`)

Written 2026-12-13 from `docs/RESEARCH-baseline.md`. Update the Score whenever a row changes. Credit only what was
seen working **under Denial on this phone**; built but untested counts as 0.

## Score so far

**97 % under Denial** (`tetris-0065`, 2026-12-20). Open: one point each in stability, sleep and camera.
The last column says where the reference port is, so it shows how much is "copy" and how much is "new".

## Score

| Area | Weight | Done | Reference (cmf-mainline, 2026-12-11) |
|---|---|---|---|
| Boot and startup | 6 | 6 | works: LK → shim → 7.2, `boot_a`, dual boot menu |
| CPU, memory, storage | 4 | 4 | works: UFS, microSD, root in a pinned file in `/data` |
| Display | 8 | 8 | works: mediatek-drm + DSI, backlight; brightness outdoors fine (user, 2026-12-19) |
| GPU (Panthor, GLES + PanVK) | 6 | 6 | works: Panthor + Mesa 26.3, Phosh GLES2 |
| Denial shell and Settings | 6 | 6 | n/a (needs Vulkan for Settings). Ours: every Settings page opened on the phone 2026-12-19 (26 pages, live values; Accessibility, Updates, Monitor, Hotspot and Lights are hidden or unavailable upstream) |
| Touch and buttons | 5 | 5 | works: FT3519, Power/Vol; everything seen working (user, 2026-12-14) |
| Stability | 5 | 4 | CPU thermal throttling seen under load; rare reset after Power-key wake; cold boot can miss Wi-Fi/modem. Ours: one reset (GPU device lost 1 s after a wake, 2026-12-16), none since; no Power-wake reset seen; journal check 2026-12-19: no spontaneous reset since 12-16 17:42 over 28 boots and 72 h up (longest 22 h, 18 h, 17 h; each other end was a flash or a requested reboot/power-off), no hung task, no OOM, no coredump, Denial started once per boot, no GPU fault; Wi-Fi reconnected after every wake |
| Sleep and battery life | 7 | 6 | Denial suspends on battery 60 s after screen-off; Power, the RTC and the charger wake it; power-off stays off; asleep 60 mA (`tetris-0065`, Wi-Fi off, modem stopped; 85 mA before GNSS stopped running all the time and MCUSYS off) against 134 mA awake with the screen on; wakes every 15 s or so (Android's alarms: one wake checked against its due time); 7.3 (`tetris-0058`) overnight: 99 mA average over 17 h, 510 suspends, no reset; USB network needs a gadget rebind after it |
| Battery and charging | 3 | 3 | works: MT6375 gauge, charging |
| Cellular data, calls, SMS | 14 | 14 | works: 5G/LTE data, VoLTE; SMS untested. Ours (2026-12-17): Vodafone DE SIM on LTE from a cold boot, ModemManager with the mtk-ccci plugin, mobile data through NetworkManager (ping, 25 MB/s download); calls in and out ring and connect, Denial's call screen comes up (tetris-dmail Voice1); 2026-12-19: an incoming call over VoLTE (IMS registered, EVS super-wideband) heard both ways ("WORKS FULLX", user); data on lte+5gnr; SMS in and out (user: sent one arrived, one received), stored for Denial's Messages; 2026-12-19 18:42 an SMS sent from the Messages app itself (state `sent` in dmail's store, user); 5G untested |
| Speaker and vibration | 3 | 3 | speaker works; vibration felt (Discord notifications), now off at the user's request |
| Microphone, earpiece, headset | 4 | 4 | phone mic works in Discord calls (user, 2026-12-14); earpiece and mic in a VoLTE call heard both ways (user, 2026-12-19); Speaker during a call heard (user, 2026-12-19) |
| Wi-Fi | 5 | 5 | works (vendor gen4m, out of tree) |
| Bluetooth | 4 | 4 | earbuds: A2DP music and HFP calls (mic through BTCVSD + cmf-btsco) seen working |
| Camera | 5 | 4 | rear and front photos in Denial's camera app through braun (V4L2 driver, Vulkan path); colour from the stock tuning ("Colors are okay", user); tap to focus near and far ("Both sharp", user) in the factory focus range; automatic refocus seen once (2026-12-19: scene change, new sweep 1 s later, sharpness up 5x); no lens shading, no GPU path, dim photos 0.6 EV under |
| Sensors (rotation, light, proximity) | 3 | 3 | rotation seen right under Denial; automatic brightness seen working under Denial (user); proximity near/far seen in steinerd; in the call of 2026-12-19 17:44 deniald turned the screen off at the ear twice and lit it again each time (its log) |
| Location (GNSS) | 2 | 2 | missing (Titan 2 has it). Ours: fix seen in mnld's NMEA 2026-12-16 (up to 26 satellites, first fix 45 s cold, 5 s warm); Android path tested with a replayed recording (tetris-location, Vela Maps): live outdoor fix in an app not seen; live positions in an app outdoors seemed to work (user, 2026-12-19) |
| Fingerprint | 2 | 2 | missing (Titan 2 has a route) |
| Android apps (Droidloom) | 4 | 4 | n/a. Ours: apps work as far as Droidloom lets them (user, 2026-12-19) |
| USB to a computer (network, serial) | 2 | 2 | works: ACM serial |
| Official Denial image (perpetua + phonewave) | 2 | 2 | n/a. Ours: linux-perpetua 7.3 kernel with Phonewave's own early userspace (`image/init-boot`) as its initramfs (`tetris-0058`) boots Phonewave's published root and Denial, everything up as on `tetris-0057`. Local build; the PRs on linux-perpetua and Phonewave are Track C |

Total weight 100.

## Plan (2026-12-14)

Goal from the user: a phone that works on its own, every feature, nothing for show. 43 points are open. The phases
are ordered by what they unblock and what they are worth; within a phase, the top item first. Each item says what is
seen now, what is missing and how it is checked. Guesses are marked.

### Needs from the user

- **A SIM card in the phone.** Cellular is 14 of the 43 open points, and the earpiece, call audio and proximity in a
  call wait on it. Also: which carrier, and whether the plan has VoLTE. The user has none yet (2026-12-14): phase 2
  waits; phases 3-7 go first.
- **A decision on the modem's NVRAM.** The modem keeps its settings through a userspace proxy (`ccci_fsd`; phonewave
  has `mtk-ccci-fsd`) that writes files on `nvdata`/`nvcfg`. AGENTS.md says never touch those. Either it writes there,
  as stock Android does, or it gets a copy in `/data`. Guess: with a copy the modem runs the same, and `nvdata` stays
  as Nothing OS left it.
- **A few minutes by hand:** feel the vibration (a tap in Denial, a ringtone preview); press Vol+, Vol- and Power in
  Denial; put the phone by a window or outside for 15 minutes with Location on. Worth up to 3 points (vibration,
  buttons, GNSS fix) for no code.
- **OK to delete** the bring-up leftovers in the phone's `/var/tmp` (about 130 MB: fingerprint HAL logs, test
  modules, the Aurora APK). The fingerprint logs may hold enrollment data.

### Phase 1: safety and small fixes: done (`tetris-0045`)

Battery temperature and stock's JEITA charger limits in the kernel driver (the charger timer is gone), the USB PHY
warning, `slot-success.service` masked (slot a is marked successful in `misc`; slot-success cannot read MediaTek's
record), braun built by `tools/build-apps.sh`, GeoClue's demo agent masked. Not seen: a JEITA transition (needs a
battery under 0 C or over 45 C).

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

Seen (`tetris-0053`): Denial suspends the phone 60 s after the last input, on battery only; on a charger the phone
stays awake (the kernel refuses sleep while VBUS is there, since the charger limits need the poll). Power, the RTC and
the charger wake it; no reset after a Power wake yet (the reference has a rare one). The fingerprint HAL no longer
blocks the freezer. Power-off stays off. Asleep 60-70 mA, awake with the screen on 134 mA.

1. **Android's wake alarms** (Droidloom's `system_server`) wake the phone through the RTC (checked: woke at 134.2 s
   for an alarm due at 134 s). Denial lights the display after every wake.
2. **The sleep floor.** 60 mA (2026-12-20, GNSS idle, cluster and MCUSYS off in use). The s2idle PSCI state without SPM
   made it worse (147 mA). Guess, in order of size: no SPM system suspend for the system states, no SPM system suspend (stock's `mtk-lpm` and SPM firmware),
   and `clk_ignore_unused pd_ignore_unused regulator_ignore_unused` on the command line. Check: drain asleep (the
   high-impedance method in `PORTING-cmf.md`), a night on battery.
3. Bluetooth and Wi-Fi wakes; the modem's (call, SMS) after phase 2.

### Phase 4: stability (3)

1. A 24-hour run of normal use: no reset, no hung session, Wi-Fi and Bluetooth still up. The reference sometimes
   misses Wi-Fi or the modem on a cold boot.
2. Known: the saturation freeze stays fixed on 0.7.5 (patch 0002, checked 2026-12-19); one boot in five the modem does not read the SIM, `tetris-modem-watch` restarts it (not yet seen on a real one); restarting `denial.service` during a
   fingerprint verify leaves fprintd claimed (boot instead); Droidloom's shutdown can stall. Fixed: every shutdown waited
   90 s for the root console on `ttyGS0` (`tetris-0054` drops it; reboot now 2.5 s). Running: the 24-hour sampler.

### Phase 5: GPU: done

Measured 2026-12-14. The host has OpenGL ES 3.1 (panfrost) and Vulkan 1.4 (PanVK, behind
`PAN_I_WANT_A_BROKEN_VULKAN_DRIVER=1`); Denial's renderer and braun use PanVK. Android has the same ES 3.1, now
declared as 3.1 (`tools/install-android-gles.sh`), and Vulkan 1.4 through PanVK built for Android
(`tools/build-android-panvk.sh`, `tools/install-android-vulkan.sh`). ES 3.2 needs geometry and tessellation
shaders, which Mesa's panfrost does not have for this GPU (the stock Mali driver does): not done here.

### Phase 6: camera, the rest (1)

1. **Automatic refocus** never fired in the user's test; only taps swept. Guess: the watch's 10 % frame-to-frame
   stillness test fails on noisy dim frames. Log its scores while the phone moves.
2. **Close range:** the test's sweeps landed at 424-451, the macro code is 758. Try an object at 10 cm.
3. **Lens shading**, from the module EEPROM (a table from 0x80) or the stock tuning.
4. **Dim light:** frames longer than 33 ms (15 fps) once gain is full; photos are 0.6 EV under now.
5. Front camera colour after the RGGB change; video recording (not tried).

### Phase 7: polish (the user's list)

1. **Look and feel:** black and orange (user's choice) is on the phone: accent, still and live wallpaper
   (`tetris-dots`), icons for every app, GTK, kitty (`tools/install-rice.sh`), a one-page home with folders
   (`home.py`), our own font Maerz (`devices/tetris/font`). Open: the battery's charging colour
   (Denial's theme tokens), screenshots of real use. Dot-matrix styles (lock and home clock, app icons, status
   glyphs) with their own Settings pages are on the phone; the depth effect (subject over the lock clock, cut on the CPU) works, seen with a CC0 test photo.
2. **Our own on-screen keyboard:** on the phone (`tools/install-keyboard.sh`): QWERTZ with a number row, German and
   English suggestions, its own Settings page (height, number row, copy and paste, terminal keys), a terminal row
   in kitty, likely letters reaching into their neighbours. Open: latency not measured against the stock panel;
   no swipe typing.
3. **Fingerprint speed:** a resident worker that keeps the HAL loaded; HBM and dimming around the touch.
4. **Droidloom:** Cut/Copy/Paste toolbar: done, our own render service (`tools/install-selection-toolbar.sh`); Paste
   seen working. Web links open in Firefox for Android; desktop Firefox is hidden (too heavy for the CPU, user).
5. **Display (7 of 8)** runs at 120 Hz, and at 60 Hz from Settings → Display since `tetris-0059` (vblanks timed, not yet
   seen by the user); what the last point needs is not written down. Check brightness outdoors and
   HBM outside fingerprint use.
6. **Denial (6 of 6):** every Settings page opened and looked at on the phone (2026-12-19), see PORTING. The saturation freeze is fixed in our
   patch fork `[cmf-denial]` (seen 2026-12-15).
7. **Clock (2026-12-15):** our app with Alarms, World, Timer and Stopwatch tabs, rung by `tetris-clock.service`
   (`tools/install-clock.sh`); alarm sounds include three tunes and own files from `~/Music/Alarms`. All tabs seen on
   the phone. Open: an alarm waking the phone from real suspend (not seen), alarm labels (no text field yet).
8. **Screenshot (2026-12-15):** Style (CMF) → Screenshot: Shrink (the screen shrinks into a thumbnail that
   "develops" until deniald's PNG is written, about 2.4 s; tap for a preview with Delete; swipe it away), Dots (an
   accent dot wave first), Denial's Flash, Off. Seen on the phone: develop, thumbnail, preview, Delete. Not seen:
   the dot wave itself (too quick for our screenshots), swipe to dismiss.
9. **Gallery and editor (2026-12-15):** `tetris-gallery` (devices/tetris/gallery, `tools/install-gallery.sh`):
   albums Screenshots, Camera and All, a thumbnail grid, a viewer (swipe, Edit, Delete to the trash), and an editor:
   crop (corners, ratios, Turn, Reset) and markup (pen, marker, arrow, box, pixelate; seven colours, three sizes),
   Undo and Redo. Save writes `<name>-edit.png` beside the picture. The screenshot preview has an Edit button. Seen on
   the phone: grid, crop drag, turn, pen, arrow, box, pixelate, undo/redo, a saved copy with the edit burnt in, Edit
   from the screenshot preview. Later the same day: a Text tool (label typed on Denial's keyboard, three sizes, bold,
   burnt in on save), a zoom chip (1×, 2×, 4×) and a Pan tool. Seen: a label typed, added, zoomed, panned and saved
   into the file. Not yet: two-finger pinch (GPUI has no touchscreen pinch), a single window when opened twice, the
   keyboard opening by itself when a label starts (a tap on the field is needed).
10. **Apps fit above the keyboard (2026-12-15):** Denial's `osk.resizeApps` (Settings > Keyboard > Resize apps
   above the keyboard) is now on, also set by `tools/install-keyboard.sh`. Seen: the Gallery window shrinks above
   the keyboard and grows back when it closes.
11. **Wallpaper and home widgets (2026-12-15, audit `docs/AUDIT-2026-12-15.md`):** Home clock (CMF) › Wallpaper:
   Live dots, Lock photo or Picture (`tetris-dots` exits unless Live dots; `tetris-dots.path` starts it again). Home
   edit mode (long press) has a Wallpaper and widgets panel: the three wallpaper choices, Choose a picture (Settings ›
   Wallpaper), From Gallery, and the widget list under the clock (add, up, down, remove; Month, Day, Year, Battery,
   Visualiser, Now playing). The Gallery viewer has Wallpaper › Home, Lock screen or Both. Seen on the phone: each
   wallpaper choice, add, reorder and remove, the Gallery setting a test picture as home (`tetris-dots` stopped,
   Denial drew the picture), the depth cut-out gone from the edit-mode preview, Steam's icon whole. Sizing is
   Denial's own resize frame (long press on the clock). Not yet tried: Gallery › Lock screen and Both. Still open:
   the keyboard opening by itself on focus (Denial's compositor shows it after a tap only).
12. **Drawer icons build from dots (2026-12-15):** each time the app drawer opens, every icon fills in dot by dot on
   the icon grid, in a scattered wave down the screen (0.9 s); Style (CMF) › Icons build from dots turns it off. Seen:
   recorded with `wf-recorder` (installed on the phone 2026-12-15; full screen needs `-g "0,0 864x1920"`, the
   output's logical size at scale 1.25): the dots build each icon, about 25 frames a second, as fast as the drawer's
   slide. The first version clipped every tile with about 500 circles per frame and ran at about 12; now 32 dot masks
   are drawn once and shared by all tiles.
   Then the masks sat on a 23×23 grid of their own, so dots were cut in half and the tile showed as ragged dots;
   now each mask frame is the icon's own dot grid (icons.py's bold or fine, by Icons (CMF) › Dot grid): the tile
   fades in, its dots pop in whole, the name fades in. The icon colour (Icon colour › accent) is applied as an image
   filter while the mask is on (a colour filter layer there was dropped and the icons showed orange until the end),
   and new icons start from the last colour. Seen in a recording 2026-12-15: whole dots, accent tint the whole way.
13. **Calculator (2026-12-15):** `tetris-calculator` (GPUI, `devices/tetris/calculator/`, `tools/install-calculator.sh`):
   keypad, the answer under the sum as you type, = moves the sum up; parentheses, percent of the number before
   (200 + 10 % = 220), ±; ÷ 0 says "Can't divide by 0". Self-test of the parser on the phone. Seen: opens with its dot
   icon in the drawer; 12 + 3 × 4 shows 24 while typing and after =.
14. **Weather (2026-12-15):** `tetris-weather` (GPUI, `devices/tetris/weather/`, `tools/install-weather.sh`): now
   (9×9 dot glyph, temperature, feels like, high and low), the next 24 hours, the week, humidity, wind, sunrise and
   sunset, from Open-Meteo for Settings › Weather's city (weatherd's cached coordinates, else geocoded) in Settings'
   unit; opens with the last forecast (`~/.cache/tetris-weather/forecast.json`), fetches when older than 15 min, ↻
   fetches now; top bar (location icon, city, Denial's Retry icon) like the Clock's, a high/low range bar per day.
   Seen: Göttingen live, 24 hours scroll sideways, 7 days, page scrolls; in a test home Berlin (geocoded, not in
   weatherd's cache) in °F and mph, and "Set a city in Settings › Weather" with no city.
   Then (same day): Places (the top bar's city opens a list; search adds cities through Open-Meteo geocoding, saved
   to `~/.config/tetris-weather/places.json`, each with its own cached forecast, an X removes one), page dots in the
   top bar, a sideways swipe on the big part between places; a dot-matrix temperature and a moving glyph (rain falls,
   rays twinkle), each switchable in Style (CMF); UV and rain today; a Rain island (24 dot columns of the chance per
   hour, brighter where 0.1 mm or more is expected, a line on when and how much); today's rain chance counts only the
   hours to come (the daily maximum counted the night before); the week shows chances from 5%. Dot grids are painted
   on one canvas each, and the glyph redraws only when its frame changes (0% CPU with a cloud, was 35%).
   Seen: Places, search with Denial's keyboard (it opens on focus), adding Tokyo, its forecast, the Rain island.
   Seen by the user: the swipe between places with a finger. Not seen: the two Style switches in Settings.
15. **Notes (2026-12-15):** `tetris-notes` (GPUI, `devices/tetris/notes/`, `tools/install-notes.sh`): each note a
   plain text file in `~/Documents/Notes` (any .md or .txt there shows up; the first line is the title), a list
   (pinned first, then the latest, with the time and two lines of the rest), search (every word, case aside), the
   pencil starts a note with the keyboard open, saves 0.6 s after typing stops and when the window closes, pin
   (`~/.config/tetris-notes/pinned.json`), delete to the trash (`~/.local/share/Trash` with a .trashinfo, so a file
   manager can restore it), an emptied note is not kept. Seen: new note typed on Denial's keyboard and saved as
   typed, pin, list, search "egg", opening a note without the keyboard, delete to the trash.
   Then (same day): Markdown formatting. A note opens to read, formatted (headings, bold, italic in the accent
   colour as Maerz has no italic face, strikethrough, code, bullets, check items, quotes, rules); a tap on a check
   item ticks it in the file, a tap elsewhere writes. While writing, a bar over the keyboard: H (#, ##, off), B, I,
   S (the selection or the word at the cursor, again to take off), list and check item (every selected line).
   Enter in a list starts the next item, Enter on an empty item ends the list; Back from writing shows the note
   formatted. Seen: all of it, on a test note (removed).
16. **Torch tile (2026-12-15):** a Torch tile in quick settings (CMF Styles' `TetrisTorchTile`, put first among the
   plugin tiles by fork.py), through `tetris-torch` (a root helper started by `tetris-torch.socket`, open to local
   users) that holds the flash chip's HWEN (GPIO 151 and 155) and sets torch mode over I2C (bus 6, 0x63, LM3644
   registers). The tile greys out ("Unavailable") when the helper can't be reached. Seen: the tile on and off in
   quick settings, the chip's enable register following it (0x8b on, 0x80 off). Not seen: the light itself (no
   camera on the back to look with). Brightness: Style (CMF) → Torch brightness, 10 to 100 % (code up to 0x60),
   changed live while on; seen in the chip's registers (80 % = 0x4d, 30 % = 0x1d).
17. **App boost (2026-12-15):** apps started from Denial get `cpu.uclamp.min` 90 while their threads run
   (`tetris-boost`, a root service; `denial-.scope.d` asks systemd for the cpu controller on their scopes), so a
   GPUI app whose frames are heavy draws at 120 Hz instead of settling at 60 with the big cores near 1.1 GHz. Seen
   with a test app (60 fps unboosted, 116 at 90); the GPU clock made no difference. A plain list scroll already
   ran at 120 unboosted. Not seen: a real app's scroll by finger, before and after.
18. **Recorder (2026-12-15):** `tetris-recorder`, voice recordings as Opus in `~/Music/Recordings`
   (`pw-record --raw` into ffmpeg). A round record button; while recording, the time, a live level meter as dot
   columns, pause and stop. Tap a recording to play, again to pause; the playing row shows progress and a delete
   (to the trash). Seen on the phone by VNC taps: record, meter moving with room sound, pause and resume, stop
   (file 5.6 s, mean -40 dB), play, pause, play to the end, delete. Not seen: a finger tap, speech near the mic.
19. **Transcription with speakers (2026-12-15):** Recorder's Transcribe button runs `tetris-transcribe`, all on
   the phone: whisper.cpp (small, q8_0) for the words, sherpa-onnx (pyannote + CAM++) for who speaks when. The text
   goes beside the recording as `.txt` and shows under the row, by speaker. Seen by VNC taps with a 54 s
   two-speaker sample: done in about 45 s, both speakers and all five turns right. Not seen: the user's own
   speech, German, more than two speakers.
20. **Contacts (2026-12-15):** `tetris-contacts`, the address book: vCard files in `~/.local/share/contacts`, the
   folder Calls and Messages already read names from. List by letter, search by name, number or e-mail, a page
   per contact with message and call buttons per number, a form to add and edit (numbers with Mobile/Home/Work/
   Other, e-mails); delete to the trash. Seen by VNC taps and typing: add, edit (kind changed, UID kept), the
   call button opened Calls with the number and Calls named it "Ada Lovelace · Home", search by digits,
   delete. Not seen: finger taps, the message button, a synced or imported vCard file.
21. **Assistant (2026-12-15):** `tetris-assistant`, Claude Code (`claude -p`, the owner's account) as the phone's
   assistant: typed or spoken (whisper on the phone) requests, streamed replies, one resumed session until New
   chat. It may only run `tetris-do` (torch, alarms, timer, notes, contacts, opening apps, volume, battery) and
   search the web. Seen: torch on and off and a 2-minute timer from the chat, a follow-up understood in the same
   session, the Sign in card, a spoken request answered aloud (Piper), the bottom sheet opened from the bottom-left
   pill with the edge light, pull-down to close. Android control through adb (`tetris-do android …`, music keys,
   YT Music search) is built; not seen working on a real app yet.
22. **Phone apps in the CMF look (2026-12-17):** Contacts, and our builds of Denial's Calls and Messages
   (`devices/tetris/apps/cmf-style.patch`): grey avatars, orange call button, a centred call screen with a
   dot-matrix clock, dots for the typed number and the contact letters, "Add to contacts" from Calls. Switches in
   Style (CMF) (`tetris_apps.*`). Seen with sample data and a stand-in call; not seen in a real call; the Settings
   rows need the shell plugin rebuilt.

### Phase 8: Track B and the official image (2)

Perpetua kernel and an official Denial image (perpetua + phonewave), once everything on mainline is done (user,
2026-12-14). A written install path for other owners of the phone belongs here.

To do (user, 2026-12-17): **a clean image for upstream with just the hardware support, nothing additional.**
Only what Denial needs to run on this phone: the kernel patches and device tree, firmware fetched from the
owner's phone, and the system services that make hardware work (`tetris-modem`, `t2-speechd`, `tetris-dmail`,
`cmf-bluetooth`, `braun`, `cmf-mnld`, the fingerprint and sensor pieces, the audio mixer setup). Left out: our
CMF style and plugin pages (Style, Lock screen, Home clock, Power, Privacy, Hotspot), our own apps, the
`denial-cmf` patches unless upstream takes them, `tetris-watch`, `tetris-lmk`, `cmf-vnc`, `tetris-sleeptest`,
debug SSH keys. Built Phonewave's way (`devices/tetris/` in its layout, perpetua's `devices-build`), so it can go
to perpetua and phonewave as pull requests. The add-ons stay installable on top as a separate package set.

### Done (details in `PORTING-cmf.md`)

Wi-Fi and Bluetooth regressions (`tetris-0017`, `0018`), camera in the build (`tetris-0017`), screen access for the
agent (`cmf-vnc`), ringtone, call vibration and touch sounds (`tetris-0023`), credits, CPU thermal (`tetris-0030`),
fingerprint unlock (`tetris-0038`), earbuds with music and calls (`tetris-0041`), camera colour and autofocus
(`tetris-0044`), phase 1 (`tetris-0045`).
