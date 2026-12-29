# Porting log (`tetris`)

## Phone

| | |
|---|---|
| Model | Nothing CMF Phone 1, A015, codename `tetris` |
| SoC | MediaTek MT6878 (Dimensity 7300), Mali-G615 MC2 |
| RAM / storage | 8 GB / 128 GB (MemTotal 7624588 kB, /data 108G) |
| Firmware | Runs Matrixx 14.0 (Android 14, LineageOS-based, `lineage_tetris`, user build). Vendor firmware from Nothing OS `UP1A.231005.007` / `2412042338` |
| Bootloader | Unlocked: `fastboot getvar unlocked` = `yes`, `secure` = `no`, product `k6878v1_64`, boot_a 64 MiB. Android props say `locked`/`green` (spoofed by the ROM) |
| Slot for Linux | `boot_a`, active slot `a`. User decision 2026-12-13: Linux replaces Android (Matrixx), no dual boot. Standing OK (2026-12-13): agents may flash test images to `boot_a` without asking each time |
| Backups | None, by user decision 2026-12-13. Kept in `vault/phone/`: LK's DTB (`lk.dtb` from `/sys/firmware/fdt`), `/vendor/firmware` tar, Wi-Fi NVRAM. Matrixx restore = reflash its release zip |

## Current state

`tetris-0074` (linux-perpetua **v7.4** plus our MT6878 delta, branch `tetris/v7.4-wip`; MT6685 and MT6363 on upstream's `mtk-spmi-pmic`, the MT6375 on upstream's MFD and charger; Phonewave early userspace) is on `boot_a`, phonewave's Denial `userdata.img` on `userdata`. Fallback image: `tetris-0068` (7.3). Denial's
session runs (`denial.service` active), Denial 0.7.12 since 2026-12-28. Matrixx is gone.

Partition names differ from the lists in `docs/BOOT-tetris.md`: modem is `modem_a/b` (no `md1img`), preloader is
`preloader_raw_a/b`, and there are Nothing partitions `nt_kmsg`, `nt_log`, `nt_reserve1/2`, `nt_uefi`. Treat `modem_*`
and `nt_*` like `md1img`: never write. No Magisk. `adb root` answers "ADB Root access is disabled by system setting"; Developer options → Rooted debugging enables it (works, uid 0).

**Next step:** the plan in `ROADMAP-cmf.md` (2026-12-14). Phase 1 is done; cellular waits until the user has a SIM.
Phase 3 (sleep): Denial suspends the phone on battery; Power, the RTC and the charger wake it; power-off stays off.
Open: the sleep floor (about 70 mA); the 15 s quiet wake (`denial-cmf` patch 0006) is installed (`denial 0.7.3-1.15`), active since the Denial restart at 15:59, not yet seen on battery. Phase 4: the 24-hour run
started 14:52 on `tetris-0054`.
Debug access: SSH `root@10.77.71.2` (USB) or over Wi-Fi with `vault/keys/tetris_ed25519` (key installed by hand). The
root autologin on `ttyGS0` is gone since `tetris-0054`; the initramfs's own ACM shell is still there. Open: modem, the sleep floor.
Denial comes from our patch fork `[cmf-denial]` (`denial-cmf/`, log entry 2026-12-15): upstream's release plus our
patches, rebuilt daily by CI. Open: the lock screen's depth effect (`wallpaper-depth` finds no GPU).

## Log

### 2026-12-28: Linux 7.4 (`tetris-0069`, `tetris-0070`); upstream drivers replace our MT6685 and MT6363 ones

How it is built: `KERNEL_BRANCH=tetris/v7.4-wip tools/build-kernel.sh NNNN`. The branch is local only, in
`out/kernel/linux`: `perpetua/perpetua/v7.4` (1d7b2e95b289) plus our whole `tetris/v7.3` delta in one WIP commit
(1d956347c059) and two fixups (7f477aa91928 `mtk_crtc_atomic_check` merged; 298850784a9a PMIF). Not pushed anywhere.
Conflicts taken: upstream's `rtc-mt6685`; our two MT6878 pmdomain files whole (upstream's four pmdomain fixes are
not ported yet); `mtk_dsi.c` keeps upstream's LPM check and our `vm_cmd_force_timeout` parameter (must go upstream).
Out-of-tree builds on 7.4: connectivity patches 0005/0006 (cfg80211 `key_type`, `ndo_eth_ioctl`), `cmf_cam.c`
`set_fmt` wrappers, haptic gets `gpio_set_value_cansleep` as a gpiod macro (`tools/build-kernel.sh`).

Seen on `tetris-0069` (sha256 66344656…; MT6685 as `mediatek,mt6685` under `mtk-spmi-pmic`, cmf-mainline `upstream-pmic/0016`):
boots `7.4.0-cmf-wifi-pmic+`, no failed units, Denial running, DSI and render node, modem connected, battery,
Wi-Fi modules, haptic, camera node, sound card, touch (`FocalTech FT3519`), audclk bound under the new core. RTC
alarm interrupt **never fired**: our PMIF dispatched RCS as nested threaded IRQs, upstream's PMIC core installs a
chained handler on the RCS line, so `handle_nested_irq` found no action and dropped it.

Seen on `tetris-0070` (sha256 0ab15a97…): PMIF back to upstream's chained RCS dispatch (`irq_eoi`,
`handle_level_irq`); only the MT6878 data, firmware clocks, bus pointers and probe-order fixes stay ours. pmic@4 is
now upstream's MT6363 layout (`upstream-pmic/0017`, applied only when the branch has upstream's MT6685 core): `mediatek,mt6363` core, `mtk-pmic-keys` (Power/Home on 48/51, 49/52),
`mt6363-regulator` (`CONFIG_REGULATOR_MT6363`) with `vcn13` and `vrf-io18` (was `vrfio18`), phandles kept. pmic@5
(MT6369) stays on our `mt636x-rf-regulator`: upstream has MT6368, a different chip. Boots, no failed units, modem
connected, `cmf-md-resources` still drives vbuck1/vbuck2/vsram-modem through the new core's regmap. RTC alarm while
awake: 9 of 9 alarms raised `rtc@580` (MT6685 INT_CON0 0x528 = 01, read singly via regmap debugfs). vrf-io18
enabled 1.82 V with its user; vcn13 off, no users (radios idle; upstream reads 1.35 V, the same setting with its
50 mV calibration that our driver ignored).
After the user's unlock: Wi-Fi connected and pings; Power key press and release reach `mtk-pmic-keys` (IRQs
174/175) and logind ("Power key pressed short"); Bluetooth powers on and scans without errors (switched off again,
as before). vcn13 stays off with Bluetooth on: conninfra does not take it through Linux.
Not checked yet: wake from s2idle by the RTC, Home key, audio playback, charging. After an alarm `wakealarm` sometimes stays set about 890 s ahead and moves with time:
another alarm user, not looked at.

`tetris-0071` (sha256 6fd9359a…; kernel fixup c737a233b432, dts `upstream-pmic/0017` extended): the modem rails
vbuck1, vbuck2 and vsram-modem are now registered only by upstream's `mt6363-regulator` (`regulators@30`, phandles
0x506-0x508 kept, `regulator-always-on`: ccci only sets their voltages and never enables them, so the core would
switch them off as unused). Upstream's addresses are relative to `reg = <0x30>` and match CMF's (0x210+0x30 = 0x240
enable, 0x21d/0x21e/0x22a+0x30 = VOSEL). `cmf-md-resources` keeps its hand-over checks (chip ID, MD power ACK, rails
on at LK's selectors 0x70/0x80/0x40) and the modem power domain; it registers no regulators now. Seen: boots, no
failed units, the three rails enabled with one user each (ccci), modem connected and attached.

`tetris-0072` (sha256 85d326ee…, kernel 86804647b6ae, dts `upstream-pmic/0018`): the MT6375 is bound by upstream's
`mfd/mt6375.c` (extended with the fuel gauge bank 0x2xx at I2C 0x1a and the AUXADC bank 0x4xx at 0x64), the charger
by upstream's `mt6375-charger` (CONSTANT_CHARGE_VOLTAGE made writable, for the warm 4.10 V), and our
`cmf-mt6375-battery` is a child (`mediatek,mt6375-gauge`): gauge, AUXADC temperature and VBAT over the MFD's regmap,
online from CHG_STAT0 power-ready, its policy (JEITA, charge limit, bypass, 1.5 A/1.5 A/4.48 V) set through the
charger's power supply, the power-ready and detach interrupts from the MFD's regmap-irq. Our `cmf-usb-input` supply
is gone; `mt6375-charger` is the USB input (`tetris-offcharge.py` takes either). Seen on USB from the PC: both
children bind, the limits land, but the charger cycled through sleep, fault, done and fast charge about five times
a second (charger IRQs +20 every 4 s, IBUS mostly 0) and the battery fed the phone. The difference to LK/0071 at
the registers: upstream's probe turns charge termination on (0x128 bit 1) and sets VREC (0x125 bit 7). Clearing
termination by hand stopped the cycling at once.
`tetris-0073` (sha256 5f21527e…, kernel 2nd commit on top): the gauge's probe clears termination again after the
charger's. Seen: no failed units; 7 charger IRQs at boot and no more; the charger holds EOC (state 5) at
4.48 V, IBUS 0.47-0.63 A from the PC port, battery +91 mA at idle; bypass sets CHG_EN 0 (TOP1 0x33 to 0x32) and
back; `rtcwake -m freeze` is refused with "charger connected, no system sleep". Not seen yet: wake on plugging in
(needs the user), a wall charger at 1.5 A, the warm 4.10 V step. Guess, not checked: the PC port limits IBUS, so the
phone under load still draws from the battery on it, as before.

Checked on 0073 afterwards (observed): s2idle wakes on the RTC alarm. With Wi-Fi and the modem on, wlan0 (IRQ 233)
and ccci-ccif0 (IRQ 217) wake it first; re-suspending until the alarm, a 30 s alarm woke it at 31 s with
`pm_wakeup_irq` = 195 (`rtc@580`). On the PC's USB port the MT6375 power-ready and detach interrupts come in pairs,
from 1 to 34 a minute, and woke s2idle three times in that run (EINT 15, IRQ 29). Not a regression: `tetris-0071`
(our old driver, flashed back for this) counted 134 in 120 s, and LK's VBUS OVP (0x121 = 0x43) and MIVR (0x123 =
0x06, 4.5 V) equal upstream's. Guess: VBUS dips at the port's current limit (IBUS 0.5-0.8 A, VBUS down to 4.54 V).
MIVR 4.6 V made it more frequent (11 against 1 in 30 s); 4.4 V was not clearly better. Untouched. A wall charger
should tell.

### 2026-12-29: clean upstream series for linux-perpetua (`tetris-0075`, `tetris-0076`)

Local branch `tetris/clean` in `out/kernel/linux` (worktree `$S/kc`), on `perpetua/perpetua/v7.4`, following
perpetua's add-device procedure (import the minimum, boot as is, then fix one thing at a time). Display, PMICs,
modem, audio and the rest of `tetris/v7.4-wip` come later as their own topic series. Commits:
- Arseniy Velikanov: the two tphy software role switch commits (the second rebased onto `devm_kzalloc_obj()`).
- Igor Belwon: MT6878 clocks (the `[TOSQUASH]` fixup squashed in), MT6878 SoC dtsi, tetris dts (SPDX moved to line 1).
- ours: root compatible binding; `/chosen/fdt-handoff` (LK names only the SoC: `stock-compatible = "mediatek,MT6878"`,
  `stock-model = "MT6878"`); `arch/arm64/configs/mt6878.config`; the dtsi's 312-line vendor `reserved-memory` copy
  dropped (LK passes the same 47 reservations, handoff output identical); tetris dts follows its bindings; LK's
  `ramoops.*` words kept; USB port as a device; `devices/tetris/{device,kernel.config,dt-schema.known}`.
- Gate 1 seen: build without warnings, `devices/check tetris` passes with dt-schema (remaining findings are the SoC
  dtsi's, listed with reasons), `devices/handoff/test` with `vault/phone/lk.dtb`: built-in tree boots.
- Open before any PR: Igor's clock commit has no Signed-off-by (only he can add it). perpetua's own MT6877 pissarro
  fails dt-schema the same way without a known list.

Test images are this kernel with our initramfs (`out/kernel/initramfs.list`) built in locally and a modules tail
from its own `modules_install`; plain gzip Image in a v4 header, no cmf shim, so LK's own tree reaches the kernel.
LK loads the kernel at 0x40000000 and its DTB at 0x47c80000 (from LK's log in `expdb`, read-only).

`tetris-0075` (sha256 52957b03…): seen: no SSH, no USB device on the host; the user saw the phone "stuck".
Recovered by fastboot flash of `tetris-0074`. No pstore, no journal from it. Cause found offline (guess until
0076 boots): Igor's dts has no `dr_mode`, so MTU3 without a role switch starts as host and no gadget appears;
our working dts has `dr_mode = "peripheral"`. After this run of reboots the SIM asked for its PUK; no SIM PIN came
from our tools (journals), and ModemManager's mtk-ccci plugin reports no unlock state or retries.

`tetris-0076` (sha256 0a2596e5…): 0075 plus the USB device mode and the kept `ramoops.*` words. Seen: boots;
USB gadget up, SSH works (so 0075's "stuck" was most likely the same boot without USB); `uname -r` 7.4.0+, model
"Nothing CMF Phone 1", `linux,fdt-handoff` marker present, kernel command line as built plus LK's four `ramoops.*`
words, pstore registered, 7.3 GiB RAM, rootfs mounted, failed units only the expected ones (audio mixer, Wi-Fi log
quieting, modem: no drivers in this kernel). Screen stayed black, which the user read as stuck: simplefb hit
"ioremap attempted on RAM pfn" (LK's `/memreserve/` keeps the splash buffer in the linear map). Also a
WARNING in `__queue_delayed_work` from `mtu3_probe`: the tphy role switch work queued uninitialised (our
`tetris/v7.4-wip` fix 0f672cc4ecf2, now folded into Arseniy's tphy commit with a note).

`tetris-0077` (sha256 3ea88475…): 0076 plus the splash buffer as `no-map` reserved memory and the tphy fix. Seen:
boots, `/dev/fb0` "simple" 1080x2400, no WARNING or ioremap message in dmesg, `devices/check` and the handoff test
still pass. A boot on the clean kernel asks no SIM PIN (no modem driver).

Phone flashed back to `tetris-0074` afterwards (read back 4f37326b…, `#85` up).

PR opened with the user's OK: https://github.com/denialwm/linux-perpetua/pull/410 (branch `pr/tetris-v74` on
github.com/taynotfound/linux-perpetua, 8031bd7887f8, 15 commits on `perpetua/v7.4`). perpetua's CONTRIBUTING needs
no Signed-off-by. Changes after the `tetris-0077` test, built (no warnings) but not booted: commits ordered as
CONTRIBUTING asks (bindings before the board tree, config fragments last, subjects `arm64: configs: mt6878:` and
`devices: tetris:`); Igor's clock commit given a description, its header split into
`dt-bindings: clock: mediatek: Add MT6878 clock constants`, commented-out `CLK_CFG_20` muxes and spaces before tabs
removed; the tphy work fix folded into Arseniy's commit with a note. Handoff: LK's tree exits 0 with ours and 2
against all 124 other built trees. Not attached: the stock tree (CONTRIBUTING asks for it). A copy without chip ID,
devinfo, masp, lk/pl-sec, kaslr-seed, `serialno` and `haptic_f0` is `$S/pr/tetris-stock.dts` (scratch, not in
git); uploading it as a gist was blocked, so the user decides how to attach it. Still open in the PR: Igor's own
Signed-off-by and the header's `GPL-2.0` licence on his commits.

`tetris-0074` (sha256 4f37326b…, kernel 1440719a976b): our doubles of upstream MT6363 drivers are gone: the polled
`mt6363-keys` (its DT node was disabled), the MT6363 half of `mt636x-rf-regulator` (vcn13, vrfio18, the PSC
interrupt controller) and the unused `mt6685-audio-regmap`; `mt636x-rf-regulator` is the MT6369's only. Seen: boots,
no failed units, 0-04/0-09 on `mtk-spmi-pmic`, 0-05 on `mt636x-rf-regulator`, "MT6363 PMIC keys" present, modem
connected and attached, battery charging. Power key not pressed on 0074 (its path is unchanged since 0070). The GPS
"failed to get regmap" line was there on 0073 too.

Doubles left (ours vs upstream): none known among the PMIC drivers. The MT6375 TCPC is upstream (`tcpci_mt6375`) but not enabled:
the USB link to the PC is the lifeline. The charger driver and ours share the charger ADC without a common lock
(a `shortcut:` comment in ours). Upstream `MTK_CONSYS`/`MT7921_SOC` has no MT6878 yet.

### 2026-12-28: what an upstream (linux-perpetua) kernel PR for tetris takes

Seen, nothing sent upstream:
- linux-perpetua `perpetua/v7.4` (1d7b2e95b289) is 2802 commits past our base (03e189ba5438). It takes device PRs
  (merged: rtwo #80, oriole #38, erhai #33). Its rules (`devices/README`, `.claude/skills/add-device/SKILL.md`):
  import only what the tree lacks, one topic per commit, no board checks, no `#include "x.c"`, **no out-of-tree
  modules, no vendor stacks**, a `devices/<codename>/` entry, an `fdt-handoff` node in `/chosen`, the bootloader's own
  tree (`/sys/firmware/fdt`) attached, `devices/check`, dt-schema, `checkpatch` per commit. Reviewers ask for
  upstream-first picks (rtwo had to take linux-next's NT37705 driver instead of its own).
- Upstream already has things we carry ourselves: `rtc-mt6685` (alarm, wakeup, PWREN; models MT6685 as one
  `mediatek,mt6685` PMIC node with an `rtc@580` child, used by tb373fu), MT6375 MFD/charger/TCPC
  (`CONFIG_MFD_MT6375`, `CHARGER_MT6375`, `TYPEC_TCPCI_MT6375`). Only MT6878 pinctrl is upstream for the SoC.
- What our running kernel is: MT6878-Mainline `tetris/v7.3` (48 commits: Arseniy Velikanov 2, Igor Belwon 4,
  "CMF mainline" 19, taynotfound 23) + cmf-mainline `kernel/patches` (19) + our `devices/tetris/kernel` (37) + the
  device tree from cmf-mainline `kernel/dts/mt6878-cmf-phone-1.dts` (not in the kernel tree) + out-of-tree modules
  (`connectivity` = Wi-Fi/BT, `disp-iommu`, `kinibi-mobicore` = TEE). Several commits mix topics (the power-domain
  commit carries +937 lines of GPU mailbox rework with the display/modem domains).
- A one-shot apply of the tetris/v7.3 delta onto v7.4 (scratch worktree, branch `tetris/v7.4-wip`, local only) leaves
  9 conflicting files: tphy, mfg and scpsys pmdomains, gpueb mailbox, mtk_crtc, mtk_dsi, rtc (taken from upstream).

Guess: the first upstreamable PR is the SoC base plus "boots with display, touch, storage, USB, battery" on v7.4, with
the MT6685 and MT6375 nodes moved to upstream's drivers. Wi-Fi/BT and the TEE are vendor stacks there and would be
later rework projects. The MT6878-Mainline authors' commits keep their authorship.

### 2026-12-28: Denial 0.7.12 (our fork 0.7.12-1.37), phonewave 2026-12-28, systemd 263; persist kept read-only

Seen:
- Fork CI failed daily from 2026-12-24 (patch 0002, the turn gate, lost its context in `output_apply.rs`). Rebased on
  v0.7.12, same change; run 52360357048 succeeded and published `denial 0.7.12-1.37`.
- `pacman -Syu` on the phone, 82 packages (log `/root/syu.log`): first try stopped on file conflicts with our Clock and
  Gallery icons (upstream packages `denial-app-clock` and `-gallery` now). Our icons moved to
  `/usr/local/share/icons/hicolor/512x512/apps/` (the `tools/install-*.sh` scripts too); second try exit 0.
  `denial-app-phone` replaced `denial-app-calls` and `-messages`.
- Our apps (`tools/build-apps.sh`): denial-apps `1a91d9e` (Denial 0.7.12's SOURCE_LOCK), gpui `5593285`, phonewave
  `eef82d6`. Calls and Messages are one app upstream now, Phone: we install `phone` in `/usr/local/lib/denial-apps`
  with `calls` and `messages` links to it. Dropped as upstream has them: our ringtone choice (Settings has sound
  pickers; calls-manager rings with the picked tone through denial-sounds), the `tetris-contacts` hook and Add to
  contacts (Phone has a contact editor; same `~/.local/share/contacts` vCards). braun: sample-shift patch rebased on
  upstream's cell averaging; **our raw-scored autofocus dropped** for upstream's sweep, which now waits for auto
  exposure and holds a photo until focused. Built clean, installed.
- `tetris_desktop` (fork.py) ported to 0.7.12: lock clock is now a theme piece (`ShellPieceSlot`, our face goes in
  `original:`), status bar geometry has `headerRoom`, OSK host is stateful (`widget.` fields, `onTyped`), icon size is a
  setting (`homeIconSizeProvider`), lock battery flag is `showBattery` (#504), unlock progress is `progress`. Dropped as
  upstream: our lock-wallpaper rule (live wallpaper on lock/home, a picked picture moves it) and our drawer patch (all
  apps and search, #472). Built on the phone, "Your plugins are running".
- **phonewave-system 2026-12-28 adds `run-persist.mount`, `persist` read-write at `/run/persist`**, and something
  started it at boot (5.2 s; `RequiredBy` goodix/qseecom secure storage, both inactive here). `tetris-modem` refused to
  start ("a writable block mount other than / is there") so the first boot had no modem. Fixed with the drop-in its
  own comment suggests, `Options=ro,noload,…` (`/etc/systemd/system/run-persist.mount.d/tetris.conf`, and in the boot
  tail for the next image). It was mounted rw once (ext4 updates its superblock on mount; nothing else wrote, as far
  as seen). After a reboot: persist `ro,norecovery`, modem up, no failed units.
- Keyboard Copy/Paste feedback (orange "Copied"/"Pasted" pill, 0.9 s) is in this desktop build (commit e9eadfd).

Not checked yet: Phone (calls, SMS, contacts) on the phone, Settings sound pickers, upstream autofocus on our
camera, the keyboard pill, systemd 263 against hapticd's sandbox (hapticd active after boot).

### 2026-12-20 night: data encrypted (PIN only), `tetris-0067`; Denial cannot start on the locked home yet

- `tetris-0067` (sha256 bef61eb7…): `CONFIG_FS_ENCRYPTION`, `FS_ENCRYPTION_INLINE_CRYPT`, `BLK_INLINE_ENCRYPTION(_FALLBACK)`
  (`tools/build-kernel.sh`). Seen: boots to `running`, modem up. No UFS inline crypto on this port; the root is
  not mounted `inlinecrypt`, so fscrypt encrypts in software (AES CE).
- `tune2fs -O encrypt,stable_inodes` on the mounted root. The user ran
  `phonewave-encryption setup --without-trustzone --recovery-key` (status: 6-digit PIN, recovery key set).
- `phonewave-encryption migrate /home/tay /var/lib/droidloom/users`: 35820 entries, 12113 MiB, all checked equal,
  6 min 19 s; it stopped Denial, droidloomd and user@1000 and started them again. `.plain` copies kept (no `finish`
  yet). `protect` moved NetworkManager, Bluetooth, fprint and the journal and deleted their plain copies.
- During the copy `tetris-watch` saw `cp` in D for 30 s and dumped CPU backtraces (sysrq l, snapshot
  `/var/log/tetris/hang-20261220-235019`); with Denial stopped they showed on the console. The user took it for a
  crash; the phone kept running.
- `cmf-tests.path` and `tetris-icons.path` wait for the PIN (`ConditionPathExists=!/run/phonewave-encryption/locked`,
  also `WantedBy=graphical-session.target`).
- hapticd failed on every start since the Denial update's systemd 262.3 ("Read-only file system"): with Do Not
  Disturb muting vibration it writes cmf-power's stand-in `/run/cmf-power/novibrator`, which ProtectSystem=strict
  now covers. Drop-in in the boot tail gets `ReadWritePaths=-/run/cmf-power/novibrator`; on the phone in `/run`
  until the next image. Seen: active with the muted and with the real-motor config.
- Reboot: `locked`, as meant, but denial.service fails: denial 0.7.5-1.25 (our `[cmf-denial]`) writes
  `~/.local/state/denial/.outputs.conf` before the PIN ("Required key not available"). Upstream fixed this in
  87b2c83d ("start on a locked encrypted home and read it after the PIN"), released in 0.7.6-1. Fork CI started:
  run 50691680547. Until then the key is unlocked from a terminal (`phonewave-encryption unlock`, the user types
  the PIN) and Denial started by hand.
- Fork CI run 50691680547 failed: our patch "Home: a switch to keep new apps in the drawer" does not apply to
  0.7.6. Upstream `denial` and `denial-plugin-manager` 0.7.6-1 installed instead (downloaded on the PC: the locked
  phone has no network, NetworkManager waits for the PIN; `pacman -U`). Our five fork patches are off until they are
  rebased. Seen: Denial starts on the locked home; the user typed the PIN on the phone: `unlocked`, Wi-Fi and mobile
  data connected, Bluetooth, fprintd active. hapticd failed again after the reboot (the `/run` drop-in is gone until
  the next image); put back by hand.
- Not encrypted: our dmail's `/var/lib/tetris-dmail` (SMS, call log); it runs before the PIN and has no sealing yet.

### 2026-12-20 evening: Denial update (0.7.5-1.25, phonewave 2026-12-20); our apps on denial-apps main

`pacman -Su` (log `/root/upgrade-20261220.log` on the phone), 29 upgrades plus three new packages. Read before
installing:
- `phonewave-encryption`, `phonewave-keymint`, `phonewave-boot` came in as dependencies, with no install scripts.
  phonewave-system's preset hook enabled `phonewave-encryption.{service,socket}` and `phonewave-boot-accept.service`.
  Encryption only starts with an explicit `phonewave-encryption setup`; after the upgrade `status` says `not set up`
  and `/run/phonewave-encryption/` holds no `locked` marker, so NetworkManager, Bluetooth and fprintd start as before.
  Do not run setup on this phone: its KeyMint helpers are for Beanpod and Qualcomm, ours is Trustonic (Kinibi), so
  it would be PIN-only and the phone would boot locked.
- `phonewave-boot` writes only on `flash`; it matches the phone by its device tree against Denial's signed list and
  says `not in the list` for tetris. `phonewave-boot-accept` runs only after a trial flash.
- New sshd config from phonewave-system: keys from `/etc/ssh/authorized_keys.d/%u` and `.ssh/authorized_keys`, so
  root's key still works.

Our Settings, Calls and Messages (`tools/build-apps.sh`) now build from denial-apps `main` `3e7dd7e` (gpui
`f81e0d2`): the package's Settings (SOURCE_LOCK `d4481cb`) does not have the changelog's Settings yet. `cmf-style.patch`
needed one import line merged in Calls' `call.rs`; `settings-tetris.patch` applied with a 3-way merge; both
regenerated. Seen on the phone after a reboot: `running`, no failed unit, modem connected, brightness kept (400), the
Security page shows "Your data is not encrypted" and "This device cannot encrypt securely".
Not checked: Fingerprint says "No reader" in Settings started over SSH; fprintd has the reader and polkit refused
`ListEnrolledFingers` to that process (not in the user's session). Needs a look from Settings opened on the phone,
and a fingerprint unlock.

### 2026-12-20: brightness kept over reboots (`tetris-backlight-save`)

Seen: after every boot the screen came up at 20 of 2047. `systemd-backlight` restores
`/var/lib/systemd/backlight/platform-1401a000.dsi:backlight:1401a000.dsi.0` and writes it only at a clean shutdown;
the file was from 2026-12-19 17:42, so resets, sysrq reboots and an empty battery all brought back that stale level.
Denial keeps no level of its own (it reads the kernel's at start). New `tetris-backlight-save.service` writes the
file every 30 s while the screen is on and the level changed. Checked: level set to 400, saved within 30 s, sysrq
reboot, screen back at 400 with Denial running. Left at 400 (the 20 was the stale value, not a choice).

### 2026-12-20: MCUSYS off idle state, sleep 60 mA (`tetris-0065`); s2idle PSCI state fails (`tetris-0066`)

Same sleep measurement as 2026-12-19 (300 s s2idle, charger high-impedance, Wi-Fi off, modem stopped, BT on,
screen off, GNSS idle):

| Kernel | Idle states | Average |
|---|---|---|
| `tetris-0064` | WFI, cpuoff, clusteroff | 65 mA |
| `tetris-0065` | plus `mcusysoff` (PSCI `0x2010007`, cmf-mainline dts patch 0015) | **60 mA** (305 s) |
| `tetris-0066` | plus `s2idle` (PSCI `0x20180ff`, min residency `0xffffffff`) | 147 mA (163 s, then a modem wake) |

Observed:
- 0065 boots (`running` in 2 min) and uses `mcusysoff` heavily: cpu0 entered it 12 382 times in the first 2 min.
  With it the little cores never pick `clusteroff`. No reset in 18 min of tests and the reboots after.
- 0066 boots, and normal idle never picks `s2idle` (usage 0), but suspend got worse. During the 163 s suspend each
  CPU entered `s2idle` once, for 92 and 347 us (`cpuidle/state4/s2idle/{usage,time}`). Guess: without SPM (stock's
  `mtk-lpm` and its firmware) the system-level PSCI call returns at once and the CPUs stay out of the deep states.
  Patch dropped; `tetris-0065` flashed back (read back `e15d6ccc…`), booted, modem connected.
- One run on 0065 ended after 13 s on a CCIF wake (`ccci-ccif0`), and one on 0066 on a DPMAIF wake: the modem FSM
  `stop` does not always silence the modem at once. Reruns were clean.

Next for sleep: system-vcore (`0x20100ff`) would need SPM as well; the rest is in
`clk_ignore_unused pd_ignore_unused regulator_ignore_unused` (not tried; risky without the drivers that own them).

### 2026-12-19 evening: sleep drain 85 to 65 mA (GNSS no longer always on); cluster idle; AOD off; `tetris-0063`/`0064`

Drain asleep, each a 300 s s2idle with the charger high-impedance (`/root/drain.sh sleep 300`), Wi-Fi off, the modem
stopped (`tetris-modem` stopped and its FSM `stop`: with ModemManager's disable alone the CCIF still wakes it), Bluetooth
on, screen off (backlight `bl_power 4`):

| Kernel | Setup | Average |
|---|---|---|
| `tetris-0061` | as before | 85 mA |
| `tetris-0064` | cluster off disabled at run time (`cpuidle/state2/disable`) | 88 mA |
| `tetris-0064` | cluster off enabled | 85 mA |
| `tetris-0064` | cluster off enabled, GNSS engine idle (new tetris-dmail) | **65 mA** (305 s); a cut-short run gave 68 mA over 101 s |

Observed:
- **GNSS ran all the time.** `tetris-dmail` (Location1 for Android and Settings) kept `/run/t2-gnss/nmea.sock` open
  from boot, and `t2-gnssd` keeps the receiver on while a client reads (`ENGINE_ON`, `SESSION_BEGIN` at boot, `gps_dl`
  traffic every second). Now as upstream dmail: it connects only between `Location1.Start` and `Stop` (or the caller
  leaving the bus; checked every 10 s), and publishes `off` otherwise. Seen: a `busctl` Start turned the engine on,
  it went `searching`, and 11 s after the caller left `t2-gnssd` logged `ENGINE_OFF`. Both callers call Start/Stop:
  Denial Settings (its README) and Droidloom's `droidloom-devices` (strings). Seen 2026-12-20 11:49 (indoors): the
  Settings switch sent Start from `denial-settings`, dmail went `searching`, the receiver ran (0 satellites indoors).
  The engine stayed off from 19:33 to 11:45 overnight; 16.5 h up on `tetris-0064` without a reset (on the cable, so
  no battery figure). Not checked yet: a fix outdoors with the new dmail, and Android apps.
- **Cluster off** (`devices/tetris/cmf-mainline/0014-dts-cluster-idle.patch`, stock's `clusteroff` PSCI state
  `0x1010001` added to every CPU's `cpu-idle-states`) works: no reset in about an hour of use and sleep tests, and both
  clusters enter it (thousands of entries a minute). The drain did not change measurably (85 against 88 mA).
  MCUSYS and system idle states are not tried yet.
- **AOD off** (user: still broken): `denial/ambient-display.json` is out of the boot tail, so `tetris-0064` brings no
  profile back; the panel's `ambient` switch reads `N`; the phone's copy is at `/root/ambient-display.json.off`.
- `tetris-modem-watch.service` is `Type=exec` now: as `oneshot`, its 3 min wait held the boot in `starting`.
  With 0064 `systemctl is-system-running` says `running` 2 min after boot.
- **Modem start right after a stop**: three times today `tetris-modem` got `AT+EFUN=1: no answer` and ModemManager gave
  the modem up (`couldn't create modem ... Unsupported device`, once `modem is unusable`). A ModemManager restart did
  not help; a second full stop/FSM stop/start did, each time. `tetris-modem-watch` now does the full restart up to
  twice (unit `RuntimeMaxSec=600`). Not seen yet: the watch acting on a real wedge.
- **Reset caused by the agent**: reading `/sys/kernel/debug/clk/clk_summary` reset the phone about 3 s later (19:25,
  boot -1 ends without a message), like `/dev/mem`. Not a stability fault; do not read it.

### 2026-12-19: SMS from the Messages app; camera refocus seen (no new image)

SMS: the user sent one from Denial's Messages app at 18:42. dmail's store holds it as `sent` (store checked for state
and time only). Not seen: the notification for an incoming SMS. ROADMAP: cellular 14 of 14.

Camera autofocus: braun on the phone is still ours (`/usr/local/bin/braun` from `tools/build-apps.sh`, Dec 17,
through `braun.service.d/tetris.conf`), although the package moved on to `2026.12.18.r18-1` (`/usr/bin/braun`,
unused). For this test a build with one more debug line (`BRAUN_DEBUG_WATCH`: each frame's score, light, settled
and the watch's counters) ran from `/run/systemd/system/braun.service.d/zz-dbg.conf` (gone on reboot).
- Phone lying on the desk, rear camera facing it: light 3 to 215 and sharpness 0.002 to 0.25 from frame to frame,
  `settled` often false. A dark scene is no test of the watch.
- The user's run (18:42:45 to :53): first sweep to 598; at :49 the scene changed (away 6 frames), it held still
  within 10 % for 5 frames and swept again to 483 about 1 s later; sharpness on the new scene went from 0.028 to
  0.155. A second change began at :51; the camera closed before it held still.
So the automatic refocus does fire in a lit scene. Guess: "does a little" (user) means its cost: it waits for the
change, then for stillness, then sweeps (about 1.5 s in all). Camera stays 4 of 5 (lens shading, dim photos).

Score 97 %.

### 2026-12-19: proximity in a call, from the log (no new image)

The incoming call at 17:44 (heard both ways, "WORKS FULLX"): 1 s after it went active deniald claimed the proximity
sensor from steinerd, then logged `call_proximity: turned the screen off: the phone is at the ear` (17:44:24),
`lit the screen` (17:44:31), off again (17:44:41), lit (17:44:44), and the call ended 17:44:45. Seen in the log only;
the user, with the phone at the ear, did not see the panel. Screen-off itself is the same DPMS path seen many times.
ROADMAP: sensors 3 of 3, score 96 %.

### 2026-12-19: the user's checks outdoors (no new image)

User, 2026-12-19: brightness outdoors was good; live positions seemed to work (GNSS in an app); Android apps work
as far as Droidloom can; autofocus refocuses "a little" by itself. ROADMAP: display 8 of 8, GNSS 2 of 2, Android
apps 4 of 4, camera stays 4 of 5 (refocus not reliable yet). Score 95 %.

### 2026-12-19: every Settings page looked at (no new image)

Settings opens a page from its command line (`denial-settings <page>`). Each id from the catalog was opened in turn
and screenshotted (kept off git). Skipped for privacy: Wi-Fi (seen before), Mobile, About and You.
- Seen, each rendering with live values and no crash: Sound, Bluetooth, Display, Display configuration, Colour,
  Shortcuts, Physical input, Desktop layout, Desktop overlays, Notifications, Power, Battery, Storage, Wallpaper and
  style, Lock screen and security, Privacy, Location, Application environment, Permissions, Apps, Android
  (Droidloom: Android 17 ready), Language and keyboard, Date and time (weather from Open-Meteo), Plugins (our CMF
  plugins listed), Developer, About Denial. 26 pages.
- Accessibility and Updates are `Hidden`, Hotspot is `Unavailable`; Monitor and Lights did not open their own page
  either. `catalog::page()` returns nothing for those, and Settings stays on the page it showed. Upstream's catalog,
  not ours.
- Started as `/usr/lib/denial-apps/settings`, Ringtone, Vibrate for calls and Touch sounds are greyed ("fixed").
  Our patched build (`/usr/local/bin/denial-settings`, `settings-tetris.patch`), which the desktop entry starts, has
  them editable: seen on its Sound page.

ROADMAP: Denial shell and Settings 6 of 6, score 92 %.

### 2026-12-19: saturation freeze checked on 0.7.5; slow shutdowns; modem without SIM: `tetris-modem-watch` (no new image)

Saturation freeze: the bar now sits in the shade's Display panel (long-press on brightness), "Color". Our patch 0002
(`topology_draining`) is in the installed `denial 0.7.5-1.22` (upstream 0.7.5 does not have it). Driven through the
control socket the way the bar drives it: 300 `color.grade.set` with `save: false` at ~60 per second (saturation
swinging -0.8..0.8), then saturation 0 saved again. Seen: none refused, deniald answered `color.grade.get` right
after, its CPU 69 ticks/s during and back to its idle 21-25 ticks/s 3 s later, no rescan lines in the log. Not done
by finger: the UI attempt lost the Display panel and landed in another app (no call made; checked).

Shutdowns (time from "System is rebooting/powering off" to the journal's end): 0.8-1.7 s on 6 boots; 15.8 s on -9 and
-1, both spent on ModemManager's AT port timeouts. The unit order is right (ModemManager stops before
tetris-modem). Both are the boots where the modem never registered (below). Droidloom does not delay shutdown now.

Modem without SIM: `could not load SIM identifier`, registration `idle`, 0 % signal on -9 (12-18) and -1 (today):
two of about ten boots since the setup settled; how the previous boot ended does not predict it (-10 and -14 ended by
sysrq, -2 and -7 were charger boots; only -10 and -2 were followed by it). Tested on a healthy modem: stop
ModemManager, tetris-speechd and tetris-modem, `echo stop` to the FSM, start them again: connected on lte+5gnr after
33 s (the warm-up registered in 2 s). New `tetris-modem-watch` (rootfs, enabled, oneshot): 3 min after ModemManager,
if the radio is on, not registered and this boot logged the SIM warning, it does that restart once. Seen: selftest,
the decision on this boot's live `mmcli` output (connected: no; the same made idle: yes), and a run that logged
"modem fine". Not seen: a real wedged boot recovered by it.

### 2026-12-19: stability from the journal (no new image)

The phone's persistent journal (1.9 GB) holds 30 boots from 2026-12-16 15:26. Read per boot: length, last lines,
crash and hang counters. Seen:
- One spontaneous reset: boot -29 (12-16, 2.3 h) ends in idle `frame_scheduler` lines, no login before it: the known
  GPU-loss reset of that day. No other boot ends that way.
- The six other boots without a clean shutdown (-28, -27, -14, -11, -10, -7) each end seconds after a root SSH login
  from the PC: a flash with `dd` + sysrq reboot or a forced reboot by the agent (the PORTING entries of those times).
  LK records no boot reason on the command line and there is no pstore, so this is read from the last lines.
- Since then: 72 h up over 28 boots; longest 22.1 h (-12, 2,616 suspends), 18.0 h (-27), 16.9 h (-8, ended by a
  power-off). In -27, -12 and -8: Denial started once, no coredump, no OOM, no hung task, no `tetris-watch` alert, no
  Panthor timeout or fault, no Bluetooth HCI error.
- Wi-Fi: in -27 (7.3's first night) it dropped at nearly every wake (516 drops, 523 suspends) and came back each
  time (517 activations); in -12 two drops, in -8 none.
Not covered: one uninterrupted 24 h boot (the longest is 22.1 h); the known Denial freeze on the saturation slider;
Droidloom's slow shutdown. ROADMAP stability 2 -> 4.

### 2026-12-19: one boot without network (SIM not read); call audio ready for a test

Seen: after a reboot out of the charger-mode boot, ModemManager logged `could not load SIM identifier: Missing +CRSM
prefix` twice, registration stayed `idle` (never `registering`), signal 0 % for 5 min; a ModemManager disable/enable
did not help. The next plain reboot: connected on lte+5gnr at under a minute, no such warning. The boot before (also
a normal one) had none either. Guess: a one-off SIM read failure at modem start; if it repeats, a modem restart
(the debugfs FSM, entry 2026-12-17) is the next thing to try. Call audio (`tetris-speechd`, `tetris-callaudio`) is
up. Test call (incoming, answered in Denial): the user heard it and was heard ("WORKS FULLX"). speechd log:
`call-start --rate 48000`, network codec EVS super-wideband (32 kHz, 24.4 kbit/s), IMS SIM1 registered (VoLTE), mute
on and off, `call-stop`. Second call: Speaker tapped, speechd got `device speaker`, the user: "Worked" (loud).
The silent 44.1 kHz stream fallback was not needed.

### 2026-12-19: AOD skipped (user's decision)

The s6e8fc3x02 runs in DSI video mode and shows bars when the stock AOD sequence is sent; no kernel fix found. The
only other route (a Denial patch keeping the output on and the phone awake while AOD shows) costs too much battery.
The user decided: skip AOD. The AOD profile stays off (`/root/ambient-display.json.off` on the phone).

### 2026-12-19: Silent mute, second try: hapticd pointed at a dummy vibrator

The user: still vibrates with Silent on. Observed: hapticd writes the motor's `gain` itself on every play
(`intensity × gain_max`, read 127 right after a `Vibrate` with gain set to 0), so the gain approach below never
worked. Now `cmf-power.py`, while Do Not Disturb and "Silent stops all vibration" are on, moves
`/etc/hapticd/config.json` to `config.json.cmf-unmuted`, writes one that points the `builtin` sysfs device at
`/run/cmf-power/novibrator` (plain files `duration`, `activate`, `gain`) and restarts hapticd; afterwards the file
goes back and hapticd restarts again. Callers still get a normal answer. Seen: muted, a 300 ms `Vibrate` landed in
the dummy (`duration` 300); switch off: the original config back, a `Vibrate` set the real gain to 127; switch on
again: muted. After a reboot while muted the dummy folder is made again and hapticd restarted. Not covered: the alarm
(`tetris-clock-helper.py` writes `/sys/class/leds/vibrator` directly), which keeps vibrating through Silent like on
other phones. Felt by the user: with Silent on, key taps and long-presses no longer vibrate.
Also reported: the Assistant's bar (bottom-left pill, fork.py) is gone since the 0.7.5 plugin rebuild. Seen
(bottom strip screenshot): the pill was drawn half off the left edge, and a swipe up from it did nothing. 0.7.5 made
`edgePanelGestureRect` the keyboard pill's own width centred in its corner, not the whole corner, and the shell
takes touches only inside its input region (`reference_input_layout_coordinator.dart`), which never held our area.
fork.py now mirrors the keyboard pill's rect to the left for the pill and adds that rect to the input region; the
pill is coloured by `SampledInk` like 0.7.5's own pills. Seen: three matching pills; an injected swipe up from the
left one launched `tetris-assistant` (deniald "launched application"), before the region patch it did not.

### 2026-12-19: Silent stops all vibration (Sound (CMF), no new image)

The user: "the silent option doesn't turn off vibration", meaning both touches/keys and notifications/calls.
Facts: Denial's Silent tile is Do Not Disturb (`notifications.doNotDisturb`); it holds back notification sound and
vibration but not touch/key haptics. Every vibration goes through `hapticd` (`org.hapticd`, sysfs vibrator
`builtin`), which has no mute. The haptic_rt driver has `/sys/class/leds/vibrator/gain` (76 at boot).
New: `cmf-power.py` (root, every 5 s) sets that gain to 0 while Do Not Disturb is on and
`tetris_sound.silent_vibration` (Settings → Sound (CMF), "Silent stops all vibration", default on) is set; the gain
from before is kept in `/run/cmf-power.gain` and written back afterwards.
Seen: with DND on, gain 0 (saved 76); switch off in settings.json: gain 76 again within 7 s; switch back to default:
gain 0. The driver takes gain 0 (reads back "gain = 0"; hapticd `Vibrate` returns normally). Not yet felt by hand:
that the motor is really still at gain 0; the Sound (CMF) page built ("Your plugins are running") but not seen on
screen.

### 2026-12-19: mobile data 45 s sooner after boot (no new image)

The user: "Data doesn't connect" after the Power-held reboot out of the charger-mode boot. Observed: data was up at
95 s (`wwan0at0` connected, lte+5gnr, 3/3 pings over the wwan link), the same as the last boots (100 s on -2 and -4):
`tetris-modem-start`'s radio warm-up waited its full 60 s and logged "not registered" on all 6 boots checked, so
ModemManager only started at about 74 s. The warm-up is now 16 s at most. Seen after a reboot: "radio warm-up: 16 s,
not registered", data connected at 55 s on lte+5gnr, 2/2 pings. The theory behind the warm-up (LTE only after a second
radio-on) is untouched; 16 s was enough for it once. The 60 s copy is in `/root/tetris-modem-start.60s` on the phone.
Off-charging (entry below): the Power-held reboot worked (the user saw the phone boot; this boot has no "missing
inherited MD" line). The unplug power-off is still untested.

### 2026-12-19: power-off on the charger came back broken; charging while off (`tetris-offcharge`, no new image)

The user: "shutting down doesn't shut down", and Wi-Fi, Bluetooth and the modem were all broken after it.
Observed in the journal: the power-off at 14:28:30 ran to "Journal stopped"; the next boot started 22 s later with
the charger connected (`cmf-usb-input` online). That boot's kernel log has `cmf-md-resources ...: error -ENODEV:
missing inherited MD power ACK` and conninfra "ECCCI Driver is not supported"; `tetris-modem.service` failed in a
loop (`tetris-speechd` restart counter 215). The kernel command line is the same as on a normal boot (no
`androidboot.mode`), so the only sign is the missing modem. Guess: with a charger present the PMIC starts the phone
again and LK boots in its charger mode (stock: KPOC), which skips loading the modem; Wi-Fi/BT fail because conninfra
needs the modem's shared memory. A plain reboot with the charger in loads the modem as usual (seen many times).

New: `devices/tetris/power/tetris-offcharge.{py,service}` (installed by `tools/install-power.sh`, enabled, ordered
before `denial.service`). At boot it waits for the modem driver to bind or refuse (up to 30 s; a normal boot binds in
well under 1 s, measured 0.15 s for the whole check). Charger online + not bound + that kernel line: runtime-masks and stops
denial, tetris-modem, tetris-speechd and ModemManager, then `tetris-offcharge-loop` keeps the backlight at 0 and fb0
blanked. Power held 1 s: `systemctl reboot` (normal boot with modem). Charger unplugged (2 checks, 4 s):
`systemctl poweroff` (stays off, PWREN cleared by perpetua 0042).

Seen on the phone: `systemctl poweroff` with the USB cable in, back up 30 s later; the service logged "charger boot
(charger online, no modem from LK)" at 6.4 s, `denial.service` had no journal entries at all that boot (never
started), backlight 0, fb0 blank 1, the loop active. Battery 100 %, "Not charging". Later seen by the user: Power
held reboots normally (modem, Wi-Fi, BT back), and unplugging during the dark charger boot powers off and it stays
off. Not seen: what the panel shows during the dark boot.

### 2026-12-19: AOD fix looked into; no kernel fix found, no image built (`tetris-0063` not used)

Desk work only. The phone was not touched.
Read: NothingOSS `android_kernel_device_modules_6.1_nothing_mt6878` (`out/nothing-device-modules`, Tetris-B4.1)
`panel-samsung-s6e8fc3x02.c`, `panel-samsung-s68fc01-vdo-aod.c`, `mediatek_v2/mtk_dsi.c`, `mtk_aod_scp.c`; perpetua's
`rm692h5`, `ams643ag01`, `nt37706`, `s6e8fc0-m1906f9`; Denial 0.7.5 `ambient_display.rs`.

Facts from the sources:
- Stock s6e8fc3x02 leaves `doze_get_mode_flags = NULL`. Its old copy is commented out, and its AOD enter and exit
  bodies are commented out too, still in Nothing OS 4.1. `mtk_dsi.c` comments that `doze_get_mode_flags` says
  "if there has CV switch in Doze mode". So this panel's AOD, as Nothing drafted it, has no switch to command mode.
  The host keeps streaming video in DOZE (`mtk_output_en_doze_switch` runs with the output still enabled).
- The stock AOD writes for this panel hold no interface-mode or self-refresh register. They only change brightness
  and voltage pages (`53 20`, `51 03 FF`, `B2`, `F4`, `B1`, `B6`, `B5`, `C3`, `F6`, `CD`, `B7 01`).
- The one MediaTek video panel with a working AOD, `s68fc01-vdo-aod` ("add for ramless AOD"), is another DDI. It
  uses its own registers (`F2 03`/`F2 0F` MIPI cmd/video, `FE 12`/`FE 10` internal VDO packet generation) and
  `doze_area` windows in a small AOD memory. MediaTek's other ramless AOD, `mtk_aod_scp.c`, needs SCP firmware that
  draws clock digits. Neither has a source for s6e8fc3x02.
- Mainline/perpetua `mtk_dsi.c` and mtk_crtc have no command-mode frame path (no TE-triggered memory write).
- Denial's AOD panels (`rm692h5`, `ams643ag01`, `nt37706`) are command-mode panels with GRAM.

Conclusion (reasoned, not tested):
- (a) A switch to command mode cannot be built from real sources. No source names the s6e8fc3x02 register that
  puts its interface in command mode, or says it has a frame memory. Taking `s68fc01`'s `F2`/`FE` values would be
  a guess.
- (b) Keeping the link streaming is the only design the stock sources back. It needs Denial changes: no DPMS-off
  while ambient, and the shell keeps drawing. It also rules out system sleep while AOD is up, because the mtk
  suspend stops the pipe and the bars come back. That costs the sleep floor on battery. It is not a kernel-only
  fix; it is not built.
- No kernel image was built. Patch 0048 stays (harmless while no profile sets the switch). AOD stays off.
  `tetris-0063` is still free.

### 2026-12-18 late: AOD shows bars; back to `tetris-0061`

Seen by the user: with tetris-0062 blanked into AOD (switch `Y`, backlight 120) the panel shows **bars**, no clock.
Matches the earlier guess (2026-12-15 Home clock entry): the stock AOD writes are for DSI command mode, and our
panel runs in video mode, so once deniald turns the output off the panel has no frame to keep. AOD is off again:
`/etc/denial/ambient-display.json` moved to `/root/ambient-display.json.off` (applies from the next blank), and
`tetris-0061` (same kernel, no profile in the boot tail) flashed back to `boot_a` (read back equal, `fc412375…`), so
a reboot does not bring the profile back. Not rebooted yet: still on 0062 until the next reboot.
Next for AOD (not started): a run-time video to command mode switch in the mainline MediaTek DSI driver (stock's
`panel_doze_get_mode_flags`), or keeping the DSI link streaming at a low rate while ambient is set. Kernel work of its
own; patch 0048 stays (harmless while no profile sets the switch).

### 2026-12-18 late: reboot onto deniald 0.7.5 with tetris-0062 (AOD)

Observed after `systemctl reboot` (USB, charging): `is-system-running` running, `denial 0.7.5-1.22` active,
Wi-Fi connected, `wwan0at0` connected (lte, 5gnr): the "EPS stat 2" search seen on the 0062 boot before was gone by
this boot. `denial-plugins status`: "Your plugins are running: denial_clock, denial_launcher, denial_pets,
denial_top_bar, tetris_desktop". AOD on deniald 0.7.5, one cycle by uinput power press: blank, switch `Y`, backlight
120; still `Y` after 70 s (one minute refresh); wake, switch `N`, backlight 1576. Journal: "waiting for the shell's
picture look=Clock", no AOD or DSI errors; 3 × smithay "Failed to destroy old mode property blob" (WARN, not known to
be new). Still not seen by eye: whether the clock is lit while blanked.

### 2026-12-18: always-on display (`tetris-0061`, `tetris-0062`)

Source of the panel commands: Nothing's own stock driver, NothingOSS `android_kernel_device_modules_6.1_nothing_mt6878`,
`drivers/gpu/drm/panel/panel-samsung-s6e8fc3x02.c`: `panel_doze_enable_start` (AOD enter) and `panel_doze_disable` (AOD
exit), about 50 register writes each (B2, F4, B1, B6, B5, C3, F6, CD pages behind `B0` offsets, plus `B7 01/02`). Nothing
ships both **commented out** and `doze_get_mode_flags = NULL` (stock has no AOD), so these writes were never used on
a shipped phone. AOD brightness has three stock levels (`B2` at offset 0x161) picked by the last backlight level
(>= 200, > 100, else).

Kernel: perpetua `tetris/v7.3` `de623f57184c` "drm/panel: s6e8fc3x02: always-on display through an ambient switch"
(patch 0048), structured like `panel-samsung-ams643ag01.c`: module parameter `ambient` (0644; phonewave's tmpfiles
`z /sys/module/*/parameters/ambient 0664 root video` makes it writable for tay); `disable` with ambient set sends the
stock AOD enter writes and keeps the panel powered (`retained`: prepare and unprepare skipped); `enable` leaves AOD only
when ambient was cleared; clearing ambient on a lit panel leaves at once. Backlight writes and fingerprint HBM are held
off while in AOD. Changes from stock: the frame-rate byte `0x60` follows the mode in use (stock fixed `01` = 120 Hz),
exit restores the backlight's level. Profile: `devices/tetris/boot/tail/denial/ambient-display.json` (output `DSI-1`,
switch `/sys/module/panel_samsung_s6e8fc3x02/parameters/ambient`, brightness 120 = stock's middle AOD level). It must
be in the boot tail: phonewave's `phonewave-ambient-display.conf` deletes `/etc/denial/ambient-display.json` at each
boot and copies it from `/usr/lib/modules/<release>/denial/`. `lockScreen.alwaysOnDisplay` is unset in tay's
settings, which is Denial's default (on).

Images: `tetris-0061` (sha256 `fc412375…`) = 0060 plus patch 0048; profile copied by hand to `/etc/denial`.
`tetris-0062` (sha256 `8cf438d9…`) = same kernel plus the profile in the boot tail. Both flashed to `boot_a` from
Linux (read back equal), booted.

Observed (Denial 0.7.4-1.19, on the USB cable, charging):
- 0062 boot: `/etc/denial/ambient-display.json` copied by tmpfiles (root, 0644), switch `root video 0664`, value `N`;
  `denial.service` active, `is-system-running` = running, no failed units, Wi-Fi connected; modem up but still
  searching ("EPS stat 2") at 4 min, `wwan0at0` not connected yet (not looked into, no link to this change known).
- Power press (uinput): deniald "always-on display profile loaded output=DSI-1", "waiting for the shell's picture
  look=Clock", "powered off KMS output through DRM DPMS"; switch `Y`, backlight faded 1576 -> 120, output off.
- Each minute: deniald powers the output on for a frame and off again (two such cycles around each minute turn), kernel
  only logs "Stage 85: restored 1 LK DSI registers" (normal at every DSI power-on), no "failed to enter/leave AOD mode",
  no DSI error. Kept up for 2 min on 0061 and 1 min on 0062, three blank/wake cycles in all.
- Power press to wake: switch `N`, backlight back to 1576, output on, mode 120 Hz.

Not seen / not measured:
- **Needs the user's eyes:** whether the panel actually keeps the clock lit and dim after the output turns off (the
  panel runs DSI video mode; stock's AOD was meant for command mode, so the panel may go black, show a frozen frame at
  normal brightness, or show garbage while the host rests), whether each minute's update shows without a flash, and
  whether waking restores normal brightness and colours (no AOD tint left) at 120 Hz.
- Battery current AOD against plain off: not measured; the phone was on the cable (charging current only).
- System sleep with AOD up: not tested (no sleep on the charger).
- If the panel goes black or wrong: removing `/usr/lib/modules/<release>/denial/ambient-display.json` needs a new
  image; quicker, turn Lock screen -> Always-on display off in Settings (plain off then unprepares as before).

### 2026-12-18 evening: Gestures page and Denial's charge controls seen on screen; Denial 0.7.5 build

Seen on screen (screenshots over VNC after a USB gadget rebind; USB network had been down since the night):
- Settings → Plugins lists Gestures (CMF); the page shows "Face down for Do Not Disturb" (on) and "Chop twice for
  the torch" (off) with their descriptions.
- Settings → Battery → Charging options: "Limit battery charging" (resume below 75 %, stop at 80 %) and Bypass
  charging "Now" / "For apps", all off (`docs/media/screens/charging.jpg`). Not toggled from the screen.
- Denial's own Hotspot row is greyed: upstream's page is `Content::Unavailable` (catalog.rs), not a missing backend
  here; Hotspot (CMF) stays the way in.

Denial 0.7.5 (upstream 2026-12-18): patches 0002-0005 apply; 0006 (sleep 15 s after a quiet wake) conflicted with
upstream's "sound holds sleep" change in `idle_policy.rs`; a 3-way merge applied cleanly, system-controls' 66 tests
pass, the patch is re-exported on 0.7.5. CI run 50379166692.
Built (`denial 0.7.5-1.22`), installed with `pacman -Syu` (15 packages; `networkmanager-denial 1.58.1-1.1` kept,
Denial's phone repo has not raised it). Plugins rebuilt on the 0.7.5 kit with `tools/install-keyboard.sh`: fork.py
applies unchanged, the const_finder placeholder is still needed (#451), "Your plugins are running". deniald 0.7.5
runs from the next reboot.

### 2026-12-18: what Denial 0.7.4 (and its phone repo) broke: plugins, mobile data; new Wi-Fi joins

Reported by the user after the 0.7.4 upgrade: plugins broken, no mobile data, can't join new Wi-Fi networks.
(USB network was down after the night, so everything below went over Wi-Fi SSH.)

- Plugins: `denial-plugins` stopped at "Preparing the release compiler" with "Missing compiler cache input:
  .../engine/out/denial_linux_arm64_release/gen/const_finder.dart.snapshot". Upstream bug denialwm/denial#451 (open;
  Denial's own 0.7.4-1 and 0.7.5-1 packages lack the file too; Flutter 3.50.3 dropped const_finder). An empty file
  at that path in the user's build-kit copy passes; `tools/install-keyboard.sh` now creates it. Two `fork.py` anchors
  moved in 0.7.4 (Wi-Fi glyph uses `resolvedLevel`; the drawer imports `material_ui`), fixed. Seen: build OK, "Your
  plugins are running: ... tetris_desktop". The stale `cache/file-digests.json` was moved to `.073-stale` (not the
  cause). Not seen on screen yet: the shell after the rebuild, the Gestures page.
- Mobile data: `pacman -Syu` replaced Arch's `networkmanager` with `networkmanager-denial 1.58.1-1` (phonewave's
  recipe, `Replaces: networkmanager`, required by `phonewave-image`), built with `-Dmodem_manager=false`: no wwan
  plugin ("'wwan' plugin not available; creating generic device"), the `mobile` profile unloadable ("no such
  connection profile"). ModemManager meanwhile re-created the modem on every resume (modem2595 by the evening) and
  nobody enabled it. Fix: `tools/build-nm.sh` builds the same recipe on the phone with ModemManager, pkgrel 1.1.
  Built in 2:48 min on the phone (`networkmanager-denial 1.58.1-1.1`, wwan plugin inside; Denial's wake patch kept),
  package kept in `/var/cache/tetris/`. Seen after a reboot, 2 min up: "Loaded device plugin: NMWwanFactory",
  `wwan0at0` connected on its own, no "dual-stack" refusal (the ModemManager fallback from 2026-12-17 holds), access
  tech `lte, 5gnr`, 3/3 pings over `wwan0-3`; plugins running; `is-system-running` = running. Open: when Denial
  raises networkmanager-denial's pkgrel, `pacman -Syu` takes theirs again (no wwan): rerun `tools/build-nm.sh`.
- New Wi-Fi: two join attempts to one access point: "4-Way Handshake failed - pre-shared key may be incorrect"
  (reason WRONG_KEY), then association rejects (status 16) on the retries; known networks still connect. Guess: a
  wrong or mistyped password (keyboard plugin was down, so the stock keyboard was in use), not the update. Not
  reproduced: that network is not in range now.

### 2026-12-17 late: mobile data after boot (ModemManager patch); Gestures (CMF) page written

Cause, from the journal of the `tetris-0060` boot: NetworkManager's `mobile` connection asks for IPv4 and IPv6;
the first ModemManager left `SupportedIpFamilies` unset (generic `+CGDCONT=?` probe at init, modem still starting,
guess: it failed or timed out; MM logs that only at debug level), so NetworkManager refused every connect ("dual-stack
addressing is unsupported"). After a ModemManager restart the property reads ipv4, ipv6, ipv4v6 and data connects.
Fix: `devices/tetris/modem/mm-0001-ip-families-fallback.patch` (applied by `tools/build-mm.sh` after the mtk-ccci
patch): a failed or empty probe falls back to all three and logs "assuming IPv4, IPv6 and IPv4v6" at message level.
Built and installed on the phone; rebooted 22:55. Seen on that boot at 2 min: the fallback line logged once, no "dual-stack" refusal from
NetworkManager, Denial 0.7.4-1.19 running, tetris-sleeptest and cmf-power active, `is-system-running` = running (the
ordering-cycle fix works). Not seen: `wwan0at0` connected (the modem was still starting when the PC was turned off);
check `nmcli dev` and `journalctl -b -u NetworkManager | grep wwan0at0` next session.

Denial 0.7.4-1.19 installed with `pacman -Syu` (53 packages: Denial, Flutter engine, Denial apps, Mesa); runs
from this reboot. Gestures (CMF) Settings page (`TetrisGesturesSettings`, switches `tetris_gestures.flip`/`.chop`)
added to `tetris_lock.dart` and `fork.py`: not built (needs `tools/install-keyboard.sh`), not seen.

### 2026-12-17: Hotspot (CMF) page and tile (no new image)

Wi-Fi hotspot as our add-on (Denial's Settings shows a greyed Hotspot row without a backend):
- Driver facts: `iw list` combinations are `managed <= 3, P2P-client/GO <= 1, #channels <= 2`, no AP entry. AP mode on
  wlan0 fails (wpa_supplicant: "Failed to start AP functionality", NM times out). `iw dev wlan0 interface add ap0
  type __ap` (root) makes ap0, and NM runs the AP there while wlan0 stays on its network (seen, 2.4 and 5 GHz
  accepted). ap0 cannot be deleted (`iw dev ap0 del`: EINVAL, also when down); a Wi-Fi power cycle (tetris-privacy's
  `switch wifi off/on`) removes it. While ap0 exists Denial's Settings Wi-Fi page reads it as the phone's Wi-Fi:
  it takes the first Wi-Fi device in `GetManagedObjects` path order, and `Devices/18` sorts before `Devices/4`
  (read in the source, not seen on screen).
- NM's connection `tetris-hotspot` (ifname ap0, mode ap, `ipv4.method shared`, WPA-PSK, autoconnect no). Name,
  password and band live in NM (system connection file); the plugin options mirror them so Settings can show and
  edit them. First run makes it with name "CMF Phone 1" and a random 12-character password (`Random.secure`).
  `shared` needs dnsmasq: installed with pacman (`tools/install-hotspot.sh`).
- polkit: tay (wheel, local seat session) may add/modify system connections (Arch's NetworkManager.rules) and
  up/down them (network-control yes for active), so the shell runs nmcli itself. Only ap0 needs root:
  `devices/tetris/hotspot/tetris-hotspot` behind `tetris-hotspot.socket` (`/run/tetris-hotspot.sock`, group wheel,
  Accept=yes; words `start`/`stop`, answer `ok` or a reason). start: refuses when `/var/lib/tetris-privacy/off/wifi`
  exists, makes ap0, waits for NM, `nmcli c up`. stop: `nmcli c down`, then the Wi-Fi power cycle to drop ap0.
- Shell plugin (`tetris_lock.dart`, `fork.py`): Settings → Plugins → Hotspot (CMF) with switch, Network name,
  Password (text rows, Settings' edit dialog), Band (2.4/5 GHz), and a Hotspot tile (after Low power). `_Hotspot`
  polls NM and `iw dev ap0 station dump` every 5 s only while on (device count). A name/password/band change is
  written with `nmcli c modify` and the hotspot re-upped if on; NM refusing (e.g. a short password) puts the
  options back. Privacy Wi-Fi off: no hotspot (page says so, tile greyed); Cellular off: the page says there is
  no mobile data to share (not blocked: the NAT goes out of the default route, so the phone's Wi-Fi when connected).

Seen on the phone: page drawn with the generated password; switch on from the page: ap0 type AP with the name,
wlan0 still connected, wwan connected, `ping -I wwan0-3` 3/3, page "0 devices connected"; band to 5 GHz while on:
NM band `a`, re-activated; a 5-char password written into settings.json went back to NM's 12-char one; tile showed
on, tap: busy, then off, ap0 gone, wlan0 reconnected in 6 s, ping over wlan0 ok; Privacy Wi-Fi off: page says "no
hotspot" and nothing started. Left: hotspot off, band 2.4 GHz, Wi-Fi and mobile data connected.
Not seen: a client joining (the PC has no Wi-Fi), so the device count above 0, DHCP and NAT for a client, and the
AP really beaconing on 5 GHz (iw shows no channel for ap0); the "Failed: ..." text on screen (the 5 s poll replaces
it); the tile's subtitle (the shade shows icons only); Denial's Wi-Fi page while ap0 exists. The plugin does not
notice a hotspot started outside it (nmcli by hand) until the shell restarts. After the other agent's reboot at
22:21 ModemManager refused to connect ("dual-stack addressing is unsupported", known); restarting it fixed data.

### 2026-12-17: charge limit and bypass charging in the kernel (`tetris-0060`)

Kernel: perpetua `tetris/v7.3` `93404d2b8b82` "power: supply: cmf-mt6375: charge limit and bypass charging" (patch
0047, exported alone with `format-patch -N` like 0046). `cmf-battery` gets writable `charge_control_start_threshold`
and `charge_control_end_threshold` (percent, 0/100 at boot = no limit) and `charge_behaviour` (`auto`,
`inhibit-charge`; others refused). Charging stops at the end threshold and resumes below the start one (below the
end one when start is 0 or not below end); end 100 is no limit. Both paths clear the MT6375 charge enable (PMU 0x120
bit 0), which JEITA already drives: enable = not JEITA stop, not at the limit, behaviour auto. A write polls at once.
The hysteresis was checked on the host with the driver's own function. Built with
`KERNEL_BRANCH=tetris/v7.3 PHONEWAVE_RAMDISK=vault/phonewave/ramdisk-0058.lz4 tools/build-kernel.sh 0060`
(sha256 `a35f0ce7…`), dd to `boot_a` from Linux (read back the same), sysrq reboot.

What the userland needs (found, no change made): UPower 1.91.5's `60-upower-battery.rules` imports the hwdb for a
battery that has the threshold files, and Phonewave's `61-phonewave-battery.hwdb` gives every phone battery
`CHARGE_LIMIT=75,80`. Denial Settings shows a charge-limit card for a UPower battery with `ChargeThresholdSupported`
and "Bypass charging" when a Battery supply's `charge_behaviour` offers `inhibit-charge`; deniald writes `auto` /
`inhibit-charge` (setting `charging.bypass`), allowed by Phonewave's `70-phone-session.rules` (group `video`, g+w).

Observed (`tetris-0060`, on the USB cable, screen on, capacity reading 100 %):
- Booted; `denial.service` active, Wi-Fi connected, modem registered, `/dev/wwan0at0`. `systemctl --failed` empty
  (`NFailedUnits=0`) yet `is-system-running` says `degraded`. Cause found for one part: an ordering cycle,
  `tetris-sleeptest.service` (`After=cmf-power.service`) against `cmf-power.service` (`After=multi-user.target`),
  both `WantedBy=multi-user.target`; systemd deleted tetris-sleeptest's start job, so it did not start this boot
  (enabled; it had been started by hand at 18:06 before). Not fixed here.
- sysfs: end 95 clears 0x120 bit 0 (0x33 to 0x32) and logs `100 %: charge limit reached, not charging`; end 100 sets
  it again. `inhibit-charge` clears it, `auto` sets it. `force-discharge`, `bogus` and 101 are refused (EINVAL). The
  `charge_behaviour` file is `root:video` 664; tay can write it.
- UPower: `ChargeThresholdSupported` true, `ChargeThresholdSettingsSupported` 3, start/end 75/80.
  `EnableChargeThreshold true` writes 75/80 (bit 0 clears at 100 %), `false` writes 0/100 (bit 0 set, `below the
  charge limit, charging`).
- deniald: `charging.bypass` true in tay's settings.json made deniald log `bypass charging ... held=true` and the file
  read `inhibit-charge` (bit 0 clear); removed again: `held=false`, `auto`. settings.json is as before apart from
  Denial's `revision`.
- Not seen: the battery current going to 0 while held. On this cable the phone drew 0.4-0.8 A from the battery
  whether charging was on or off (screen on, battery at 4.45-4.49 V), and the status stayed `Discharging`. A held
  battery reads `Not charging` only when the current is within 30 mA. Needs a stronger charger and a battery below
  CV to see.
- Not seen on screen: the Settings → Battery controls (no screenshot; the phone was just rebooted and may have been
  at the lock screen). UPower's properties and `charge_behaviour` meet every condition the Settings code checks.
- Left: limit off (UPower `ChargeThresholdEnabled` false, 0/100), `charge_behaviour` auto, charging enabled. The
  user's Denial settings had no charging keys before.
- Not yet: thresholds survive a reboot only through UPower's own state (`/var/lib/upower/charging-threshold-status`),
  not tried across a reboot.

### 2026-12-17: motion gestures (`tetris-gestures`, no new image); Denial 0.7.4 build

`devices/tetris/gestures/tetris-gestures.py`, user service `tetris-gestures.service` (enabled globally),
`tools/install-gestures.sh`. Reads the accelerometer (`iio:device0`, icm4n607 behind the SCP, scale 0.001 m/s²,
about 16 new values a second, a 3-axis read costs about 0.5 ms). Options in `settings.json` plugins:
- `tetris_gestures.flip` (default on): face down for 2 s turns Denial's Do Not Disturb on
  (`notifications.doNotDisturb`, written as an outside edit); picking the phone up turns it off again, only if
  the gesture turned it on. Polls at 2 Hz.
- `tetris_gestures.chop` (default off): two swings along the long axis, 1.2 g away from the running mean,
  0.15-0.7 s apart, toggle the torch through `/run/tetris-torch.sock`. Polls at 20 Hz while on.
Seen: selftest on made-up samples passes; on the phone the service runs, 0 CPU ticks in 20 s at rest with the
flip only. Not seen: a real flip or chop (nobody moved the phone), Denial following the outside edit of
`doNotDisturb` (DND is kept on for the tests, so the flip changes nothing now). No Settings page yet.

Fixed (found by the charge-limit work on `tetris-0060`): `tetris-sleeptest.service` (`After=cmf-power.service`) and
`cmf-power.service` (`After=multi-user.target`, but wanted by it) made an ordering cycle; systemd dropped the
sleep test's start job at boot and reported `degraded`. Both `After=` lines removed. Seen: both active,
`is-system-running` says `running`. Not seen yet: a boot with the fix.

Denial 0.7.4 (upstream, 2026-12-17 16:17): our `denial-cmf` patch 0001 (keep saving settings after an outside
edit) is upstream as #428 and no longer applies; dropped. The other five apply in order on 0.7.4 (checked with
`git am` on `v0.7.4`). CI run 50159648186 failed on 0001; rebuilt after the drop.

### 2026-12-17: proximity in calls already in Denial; reset check

Proximity at the ear: deniald (`call_proximity.rs`, Denial 0.7.3) turns the panel off while a `call` notification of
`lockScreen.callsApp` (`org.denialwm.Calls`) stands and the proximity sensor says near; touches are dropped while
dark. calls-manager posts that notification during a call. Seen: a hand-made `call` notification (desktop-entry
`org.denialwm.Calls`) made deniald log `claimed a system sensor sensor="proximity"`; closed again after. Seen
earlier (`tetris-0012`): steinerd's proximity goes near/far when covered. Not seen: the panel going dark at the ear.

Resets: the 22 boots in the journal end either with `Journal stopped` (clean) or with a root ssh login (our
dd + sysrq reboots for test images). The only crash is still 2026-12-16 11:13 (Vulkan `ErrorDeviceLost` 1 s after
a wake); no panthor error in any boot since. Sleep only happens on battery, so it cannot be repeated on the cable.
Later: tried on the cable with `cmf_mt6375_battery.sleep_on_charger=Y` (the driver's test switch, set back to N
after): 20 cycles of `pm_test=devices` (every driver's suspend and resume, no sleep) and 4 real s2idle sleeps of
45 s woken by `rtcwake` (a fifth was refused, rc 1), with Denial drawing. No panthor error, no DeviceLost, no reset.
Not repeated: the long sleep (6.5 min) before the 12-16 reset. Next try: sleeps of 5-10 min on battery.

`tetris-sleeptest.service` (`devices/tetris/power/tetris-sleeptest.py`, installed by `tools/install-power.sh`,
enabled; the user allowed it 2026-12-17): on battery at 30 % or more, with the screen off and no touch for 2 min, it
sleeps 5-10 min (`rtcwake -m freeze`), then presses Power through a temporary uinput device so Denial lights the
panel and draws, checks the journal for `ErrorDeviceLost` and panthor faults after 8 s, and presses Power again.
A wake by the user, or a touch, is left alone. 24 cycles per unplug at most. Read the results with
`journalctl -u tetris-sleeptest`. Seen on the cable (driver's sleep rule lifted by hand): the presses turn the panel
off and on, the GPU check finds nothing, the service waits while the phone is not discharging. Seen: Wi-Fi's IRQ
(192, `wlan0`) ends some sleeps at once; those are retried, not counted. Not seen yet: a cycle on battery.
Stop and disable it once the reset is understood.

### 2026-12-17: Privacy (CMF) page and tiles; Location1 says "off" (no new image, uncommitted)

Shell plugin (`tetris_lock.dart`, registered by `fork.py`; rebuilt with `install-keyboard.sh`, "Your plugins are
running"):
- Settings → Plugins → Privacy (CMF): one switch per class with what off means, and "Quick settings tiles".
  Settings pages are declarative (plugin options in settings.json, drawn by the Settings app), so each switch is
  the option `tetris_privacy.CLASS`; `_Privacy` (a provider in the shell, D-Bus through `package:dbus`) calls
  `Set` when the option changes and sets the option back to the daemon's on/off on every PropertiesChanged.
  Busy and error go into the row's description ("Switching…", "Failed: reason"); `DenialShell` watches the
  provider so the page is published again. The Settings app can't show a spinner or disable a switch: a flip
  while busy is dropped and the switch snaps back to the daemon's state.
- Quick tiles Camera, Microphone, Location (after Torch and Low power; icon only in the shade, grey when off,
  greyed while switching). Hidden by the page's tiles switch. No Cellular/Wi-Fi/Bluetooth tiles (Denial has its
  own Wi-Fi/Bluetooth/Mobile data tiles; cellular takes 2 minutes).
- Seen: camera and mic off from the page (status off, no `/dev/video*`), back on from the tiles (status on,
  `/dev/video0` back); settings.json switches follow. Busy and error text not seen on screen (too fast / no error).
  Cellular, Wi-Fi, Bluetooth not switched from the UI.
- Camera off: Denial's camera app fails to open (no device); nothing added for it.

tetris-dmail: Location1 State is "off" (empty position and satellites) while `/var/lib/tetris-privacy/off/location`
exists (test `privacy_off_hides_the_fix`; 23 tests, no warnings). Installed; seen: location off gives State "off",
on gives "searching" again.

### 2026-12-17: Privacy switches, drivers off (`tetris-privacy`, no new image, uncommitted)

New: `devices/tetris/privacy/` (Rust daemon + `switch` shell script), `tetris-privacy.service`, D-Bus policy
`etc/dbus-1/system.d/org.tetris.Privacy1.conf`, drop-ins `50-tetris-privacy.conf` (braun, cmf-mnld, cmf-gnss,
tetris-modem, ModemManager, cmf-bluetooth: `ConditionPathExists=!/var/lib/tetris-privacy/off/CLASS`),
`tools/install-privacy.sh`. Installed on the phone and running.
Interface: system bus `org.tetris.Privacy1` `/org/tetris/Privacy1`, properties Camera, Microphone, Location,
Cellular, Wifi, Bluetooth (s: on/off/busy/error), Errors (a{ss}), `Set(s class, b on)` (returns at once, result
by PropertiesChanged). Reads open to all; Set only for group `wheel` (tay). CLI `tetris-privacy status|set CLASS on|off`.

Facts found: `CONFIG_MODULE_UNLOAD` is off, so no module can be unloaded; every switch is an unbind or a power-off.

Observed per class (each cycled off and on through the daemon, ending on):
- camera: `cmf-cam` unbound from `soc@0:camera-power-test` and held by `driver_override`: `/dev/video0`,
  `/dev/media0`, all subdevs gone; holders are killed first (tested with a process holding `/dev/video0`).
  On: bind in <1 s, braun lists both sensors.
- microphone: DAPM pins `Mic input 0/1/2` off. During a capture: Mic input, MIC_BIAS_0, PGA_L, ADC_L Off; 1 s
  of capture all zeros. The daemon holds `SNDRV_CTL_IOCTL_ELEM_LOCK` on the three switches: amixer writes (root
  and tay) are refused. Playback unaffected. Not a driver unbind: the card is shared with speaker and earpiece.
- location: cmf-gnss and cmf-mnld stopped, `/dev/gpsdl0`, `/dev/gpsdl1`, `/dev/gps_emi` removed; kernel logs
  the GDL link CLOSED. On: nodes made again from sysfs, services active in 1 s. Unbinding `18c00000.gps` would not
  help: the vendor `gps_dl_remove` only clears a pointer and the char devices come from module init.
  tetris-dmail's Location1 State stays "searching" while off (stale; fixed above: now "off").
- cellular: ModemManager stopped, FSM `stop`, tetris-modem stopped: FSM `stopped`, no `/dev/wwan0at0`, Data1
  "off". On: 102 s to "on", Data1 connected at 110 s. A raw restart earlier saw `AT+EFUN=1: no answer` and a
  180 s start timeout; the second start worked, so the switch retries once. After each modem restart (twice
  seen) the first ModemManager refused every connect ("dual-stack addressing is unsupported") until it was
  restarted; the switch restarts it when Data1 is not connected 30 s after (lowered from 90 s, not re-tested).
- wifi: rfkill soft block, then `0` to `/dev/wmtWifi` ("WMT turn off WIFI success"): p2p0/p2p1 go, wlan0 stays
  as a down interface whose scans fail. On: `1`, unblock, NetworkManager's radio flipped off/on (without it
  wlan0 stayed "unavailable", wpa_supplicant had dropped it); connected in 6 s. NetworkManager's own Wi-Fi
  setting is kept in `/var/lib/tetris-privacy/wifi-radio` while off.
- bluetooth: tetris-btpower and cmf-bluetooth stopped: `BT turn off OK`, ConnInfra power off for BT, no hci0.
  tetris-btpower must stop first, or it saves the vanishing adapter as the user's "off" (seen once; fixed by hand).
- Boot path, without a reboot: daemon restarted with camera and mic off: both re-applied, mic lock back; braun
  start skipped by its condition. A real reboot with switches off is not tested. Not tested: the "error" state.

### 2026-12-17: Data1 and the rest of Modem1; mobile icon and Settings' Mobile network page work

Commit 7e0e019. Denial's shell reads dmail, not ModemManager, as soon as `org.dmail` has an owner, so after
tetris-dmail took the name the mobile icon was empty until `Data1` existed.
- `devices/tetris/dmail/src/data.rs`: Data1 through NetworkManager's modem device (Enabled, State, Interface, Apn,
  Address, Dns, Mtu, Since, Drops, LastFailure; SetEnabled, Reconnect). The switch is kept in
  `/var/lib/tetris-dmail/data` (no file = on). Modem1 now also has PinRetries, Number, Attached, RadioPowered, Ims
  ("off"), LastReject; UnlockPin, SetRadioPower, RestartRadio; Restart answers NotSupported.
- Seen: status bar shows `5G` and bars (the modem reports LTE + 5G NR). Settings > Mobile network: operator,
  "5G · Good", Mobile data switch on and Connected, APN, address, DNS, MTU, data link, Attached. SetEnabled
  false/true: data down, back within 5 s on a new interface name (wwan0-1, then wwan0-3), ping fine.
- Not checked: SetRadioPower (airplane), RestartRadio, UnlockPin, the quick tile.

### 2026-12-17: CMF look for Contacts, Calls and Messages (no new image)

- Calls and Messages are now our builds: `devices/tetris/apps/cmf-style.patch` on the pinned denial-apps rev
  (4a9576d; the phone's r140 packages are from a4d55b6, no change in calls, messages or the libraries between them),
  built by `tools/build-apps.sh` and installed in `/usr/local/lib/denial-apps/{calls,messages,messages-notifier}`.
  Desktop entries in `/usr/local/share/applications` point the launcher and calls-manager (it reads
  `org.denialwm.Calls.desktop`) there; `messages-notifier.service.d/tetris.conf` runs the notifier from there, and
  it and Calls start the `messages` beside them. Contacts opens `/usr/local/lib/denial-apps/*` when installed.
- The patch: `denial_look::Look` gets `cmf` (plugin keys `tetris_apps.style` on, `tetris_apps.dots` on,
  `tetris_apps.avatars` mono/accent/colour, default mono) and `Look::avatar`, `Look::call_fill`; `denial-look-gpui`
  gets `dot_text` (5x7 digits, `: + * # -`). Apps follow changes to settings.json through Denial's SettingsWatch.
  - Calls: grey avatars, call and answer buttons in the accent (orange), call screen centred on the caller (128 px
    avatar, 32 px name) with the clock in dots, Decline/Answer named under the buttons, controls that are on in the
    accent, the keypad's number in dots. "Add" (number page) and "Add to contacts" (long press on a recent) run
    `tetris-contacts --add NUMBER`, only when `/usr/local/bin/tetris-contacts` exists.
  - Messages: grey avatars (bubbles already take Denial's accent, orange).
  - Off (`tetris_apps.style` false): Denial's colours, green call button, the old call island.
- Contacts: one list island with the letters in a column beside the contacts (dots, or text with dots off), grey
  avatars (or accent/colour), larger rows; Delete contact in the error colour and only on a second tap;
  `tetris-contacts --add NUMBER` opens the new-contact form with the number; follows settings.json changes.
  `tools/install-contacts.sh` now removes its copies from out/apps afterwards (a stray `out/apps/Cargo.toml`
  broke the denial-apps workspace build through braun).
- Settings: three rows in Style (CMF) (`tetris_lock.dart`: "Phone apps: CMF look", "…: dot-matrix",
  "…: avatars"). Not on the phone yet: the shell plugin was not rebuilt (`tools/install-keyboard.sh`), so the
  rows do not show until then; the apps use the defaults. Later the same day: plugin rebuilt
  (`tools/install-keyboard.sh`, "Your plugins are running"); the rows themselves not looked at yet.
- Seen on the phone (sample data only, in a sandbox: private session bus, no system bus, a copied settings file,
  six made-up contacts): Calls recents and keypad, a number's page with Add, Add opening Contacts' form with the
  number, Contacts list (dots, and text + colour avatars), the armed Delete, Messages list; the in-call screen
  incoming and talking through a stand-in org.dmail on a private bus (scratchpad `fakedmail`, not in git), and
  with the style off. Installed with `tools/build-apps.sh` (17:10): `messages-notifier` runs from
  `/usr/local/lib/denial-apps`. The calls-manager-spawned Calls started before that is still the old binary until
  it closes. Not seen: a real call on the new screen, Mute/Speaker on in the accent, messages-notifier
  starting our Messages, the Settings rows.

### 2026-12-17: SMS into Denial's Messages (Messages1); call audio path through t2-speechd (not yet heard)

Commit 2a833e5.

SMS:
- `tetris-dmail` serves `org.dmail.Messages1` (`devices/tetris/dmail/src/messages.rs`, store in `sms.rs`, file
  `/var/lib/tetris-dmail/sms`) and a small `Modem1` (State, Technology, Signal, Operator, Roaming, SimSlot).
- Received SMS (ModemManager state 3) are written to the store first, then deleted from ModemManager. If the write
  fails, the SMS stays there. Send: ModemManager Create + Send; the message is stored as `sending`, then `sent` or
  `failed`. Peer matching is dmail's (last 9 digits). No MMS: the parts calls return empty.
- Seen: the one SMS on the SIM was imported ("sms 1 stored") and then gone from `mmcli --messaging-list-sms`;
  `ListConversations` shows one conversation, 1 unread. 19 host tests pass.
- User (2026-12-17, later): the test SMS sent from this phone arrived, and the phone received one. Not checked:
  Send from the Messages app itself, the notifier's notification.

Call audio (facts from refs/titan2-tools/tools/speechd and our patch 0019):
- The modem's speech is switched by `t2-speechd` over `/dev/ccci_aud` (speech on 0x2F20, off 0x2F21, gains), not by
  AT. ModemManager's mtk-ccci plugin sends `call-start`/`call-stop` to `/run/t2-speechd.sock` while a call is
  dialing, ringing out, active or held. Our rule had switched that off (`SPEECHD_SOCKET=""`); now removed.
- `tetris-speechd.service` runs it as cmf-mainline does: `-c hw:C1 -P hw:C1,2 -f 48000 -r 0 -A 0`, built by
  `tools/build-modem.sh` (now also `speechd`; `TOOLS="speechd"` builds only that). `-r 0`: speechd sets only the
  PCM 1 switches and holds the Voice Call PCM (`hw:C1,2`, the hostless front end of patch 0019). The codec routes
  (RCV Mux, Earpiece Switch, Handset Volume 7, the mic muxes) are `cmf-audio-mixer`'s, set at boot; read back
  on the phone as set.
- Seen: speechd up, `modem alive: header version 0xaa55, speech version 0x3000`, `status` = modem ready,
  call off. LTE came back after the ModemManager restart that picked up the rule.
- Speaker and Mute on Denial's call screen: phonewave's `callaudio` failed (no UCM for the card) and is masked
  for the user; `tetris-callaudio` (`devices/tetris/callaudio`, `tools/install-callaudio.sh`, user unit) serves
  `org.callaudio.CallAudio1` (Muted, Speaker, Volume, VolumeMax, Active) and passes them to speechd (`mute`,
  `device`, `volume`). The socket is `root:audio` 0660 for it. Seen without a call: setting Muted/Speaker
  changed speechd's `status` and back. While Speaker is on in a call it plays silence at 44.1 kHz through
  PipeWire (`pw-cat`), for the AW88261's clock (guess, from cmf-mainline). If the speaker stays silent in a
  call, try call-stop + `call-start --device speaker` as cmf-mainline does.
- Not tested: a call with audio (the user can't test now). Guess: earpiece first; the AW88261 speaker may need a
  silent 44.1 kHz stream during a call (cmf-mainline's cmf-callaudio.py does that).

### 2026-12-17: 60 and 120 Hz at run time (`tetris-0059`); Power (CMF) with a low power mode

Kernel: perpetua `tetris/v7.3` `d5638429c6ab` "drm/panel: s6e8fc3x02: offer 60 and 120 Hz at run time"
(patch 0046). The panel offers both modes, the same 377.349 MHz clock with a vertical total of 2432 (120 Hz) or
4864 (60 Hz). prepare sends the frame-rate command for the mode being enabled (`0x60 0x01` 120 Hz, `0x60 0x21`
60 Hz); `refresh_hz=` only picks the preferred one. Built with `PHONEWAVE_RAMDISK` as `0058`, flashed to `boot_a`.

Observed (`tetris-0059`):
- `/sys/class/drm/card0-DSI-1/modes` lists 1080x2400 twice; Denial's `outputs.get` offers 120000 (preferred) and
  60000 mHz, so Settings → Display has the choice.
- `outputs.apply` to 60000: the DRM state holds the 4864-line mode, DSI logs its modeset, vblanks time at 59.6 Hz
  (`DRM_IOCTL_WAIT_VBLANK`, 60 in a row). Back to 120000: 119.2 Hz. 120, 60, 120 again: same. No new kernel warning;
  Denial stays up. Not yet seen by eye on the panel (flicker, colour shift at 60 Hz).
- `/usr/local/bin/denial-ctl.py` on the phone (copy in `devices/tetris/power/`): one control-socket request, or
  `rate MILLIHZ` to put the built-in panel at a rate without saving it.

Power (CMF), new (`devices/tetris/power`, `tools/install-power.sh`; page and tile in `tetris_lock.dart`, registered by
`fork.py`):
- Settings → Power (CMF): Low power mode; Turn on automatically (never, 10, 15, 20, 30 %; on battery only, the
  charger ends it); Screen at 60 Hz; Slower processor and graphics. A Low power tile next to the Torch.
- `cmf-power.service` (root) reads `plugins["tetris_power.*"]` every 5 s. On: little cores capped at 1.4 GHz, big at
  1.6 GHz, GPU devfreq at 553 MHz, panel at 60 Hz through the control socket (not saved); off: the hardware maxima and
  the rate from before (kept in `/run/cmf-power.hz`, so a restart of the service mid-mode still goes back).
- Seen: switching `tetris_power.on` in settings.json gives 1400000/1600000/553000000 and 59.6 Hz within 8 s, and off
  gives 2000000/2500000/1047000000 and 119.3 Hz; the same after restarting the service mid-mode. The desktop plugin
  rebuilt with the page and tile (`install-keyboard.sh`, "Your plugins are running"); page and tile not yet seen on
  screen, and the automatic level not yet tried on battery.
- Guess, not measured: the saving. The panel's share at 60 Hz and the caps' share need a battery run each.

### 2026-12-17: calls and SMS at the modem; Denial's call screen through tetris-dmail

Observed (Vodafone DE, LTE, `+CIREG: 2,1,5`, CS registered on AcT 13):
- The user sent an SMS and called: ModemManager received the SMS (stored on the SIM, `deliver`) and the call
  (`ringing-in`, then terminated when the caller hung up). Denial showed neither.
- With the user's OK, to the number that called: an SMS from `mmcli` (`sent`; arrival not confirmed yet) and a
  call (`ringing-out` about 18 s, then `active`).
- Denial's Calls app, `calls-manager` (ringing banner, call over the lock screen) and Messages use phonewave's
  dmail API (`org.dmail.Voice1`, `Messages1`, `Modem1`). dmail itself drives only QMI and Samsung SIT modems
  and is off here; the name `org.dmail` was `tetris-location`'s (Location1). `tetris-location` is now
  `tetris-dmail` (`devices/tetris/dmail`, `tools/install-dmail.sh`): Location1 as before plus Voice1 from
  ModemManager (calls read every 500 ms; Dial, Answer, Hangup, SendDtmf, Hold/Resume through HoldAndAccept;
  call log in `/var/lib/tetris-dmail/calls`). Unit tests pass. The user called again: the call screen came
  up and the call connected (user: "ugly but works"); no sound.
- `callaudio` (user unit) stays "activating": `failed to import hw:0 use case configuration -2` (no UCM profile
  for the sound card). Call audio: open.

Not done: Messages1 (SMS in Denial's Messages), call audio, `Modem1`.

### 2026-12-17: LTE mobile data from a cold boot

Observed on the phone (Vodafone DE SIM, same place as before):
- The modem starts with no PDP context (`AT+CGDCONT?` answers only `OK`) and voice-centric (`+CEMODE: 1`);
  both come back after every reboot (the modem's NVRAM is a RAM copy). `AT+CEER`: `0,NONE`; `+CAVIMS: 0`.
- By hand, ModemManager stopped: `AT+CFUN=4`, `AT+CGDCONT=1,"IPV4V6","web.vodafone.de"`, `AT+CFUN=1` (in a
  modem session where ModemManager had already sent the initial-attach APN and had the radio on once):
  `+CEREG: 1` with AcT 13, `+COPS: ...,13`, a default bearer as cid 0. With ModemManager started again: LTE,
  NetworkManager connected, ping 0 % loss, 18.6 MB/s download.
- From a cold boot, the context, `+CEMODE: 2` and the initial-attach APN (`APN_SET_IA_REQ`, accepted) all set
  before the first radio-on: still 2G; EPS goes to "unknown" (AcT 13). A plain `AT+CFUN=4`/`AT+CFUN=1` without
  ModemManager on that boot: 2G. Radio off (`AT+CFUN=4`) and ModemManager started again: LTE, twice.
- So the first radio-on after a modem start ends on 2G and the second gets LTE. `tetris-modem-start` now sets
  the context (APN from `79-mm-tetris.rules`) and `AT+CEMODE=2`, turns the radio on once (`AT+EFUN=1`; a
  plain `AT+CFUN=1` left the radio off, no registration in 60 s, and ModemManager then stayed "searching"
  until a modem restart) for up to 60 s, then `AT+CFUN=4`; `79-mm-tetris.rules` turns on the plugin's
  initial-attach APN (`ID_MM_MTK_CCCI_IA=1`). Result after a modem restart: LTE. After a cold boot: LTE,
  signal 40 %, ping 0 % loss (36 ms), 25 MB/s download, Denial running. On the cold boot the warm-up logged
  "not registered" after the full 60 s; the modem restart registered after 44 s.

Guesses, unchecked: the modem picks its carrier profile (SBP 6) from the SIM during the first radio-on and
applies it at the next one, which is what Android's RIL radio restart after `+EMCFRPT` would do. Which of
the three settings LTE needs was not tried one by one: the context alone, from a cold boot, was not enough.
The warm-up delays "modem ready" by up to 60 s.

### 2026-12-17: the modem's carrier files (MCF) served; modem restart without a reboot; LTE still not attached

The user: LTE worked on this phone under Android. No Android boot for a comparison (it would mount `userdata`,
where Linux lives); Android's partitions only read: `super`'s table parsed, `vendor_a` and `mcf_ota_a` mounted
through read-only loops with `ro,noload`.

Observed:
- Android's vendor: `ro.vendor.mtk_single_bin_modem_support=1`, `persist.vendor.radio.mtk_dsbp_support=3`; the
  fstab mounts `mcf_ota` at `/mcf_ota`. `mcf_ota_a` (ext4, 3.9 MB) holds the MCF carrier files
  (`mtk_default/MTK_MD_OTA_CONFIG.ini` says `T:\mtk_default`, `MTK_OTA.mcfota`, `MTK_OPOTA_SBPID_*`,
  `MTK_NWOTA_SBPID_*`) and `misc_data` (PLMN tables, certificates). Our file server had no `T:` (mdota) and no `R:`
  (etc_md = Android's `/vendor/etc/md`).
- `tetris-modem-start` now copies `mcf_ota_a` to `T:`; `tools/copy-modem-vendor.sh` copies `/vendor/etc/md` once to
  `/usr/local/lib/cmf-modem/etc_md` (not in git), served as `R:`. With `t2-ccci-fsd -v` for one boot: the modem
  opened `MTK_MD_OTA_CONFIG.ini`, `MTK_OTA.mcfota`, `MTK_OPOTA_GENERAL`, `MTK_OPOTA_SBPID_6`,
  `MTK_NWOTA_SBPID_6` and `misc_data/plmn/TS25/2/62.txt`; `AT+ESBP?` gives SBP 6; `SBP_L5_AUTO_DEACT_RSP` went from
  0 to 1. First EPS report went from "denied" to "unknown" (AcT 13); still 2G (EDGE) in the end.
- Modem restart without rebooting the phone: `echo stop > /sys/kernel/debug/d180000.mddriver/fsm`, then
  `systemctl start tetris-modem` (the check of the idle voltages after "stop" now matches the prefix only:
  vmodem was 531250 uV, not 575000) and ModemManager: back to ready, registered on EDGE. Stopping the service
  alone leaves the FSM at "ready" and the next start refuses it. After the restart with the MCF state in RAM:
  EPS not registered (0), 2G.

Guesses, unchecked: Android's RIL applies MCF and then resets the modem (`+EMCFRPT: 3,1, reset modem` in
libmtk-ril.so); a restart did not change the result here. Other things Android's RIL sends are still unknown.

### 2026-12-17: ModemManager owns the modem; mobile data through NetworkManager; LTE still refused

Observed (`tetris-0059`, cold boots):
- `tools/build-mm.sh` builds ModemManager at titan2's commit (fcc9d19f, 1.25.95) with Serlk's mtk-ccci plugin on the
  phone and installs it under `/usr/local` (rpath, so Arch's older libmm-glib in `/usr/lib` is not loaded; no
  QMI/MBIM/QRTR, Arch's libqmi 1.38 is too old for this snapshot). The plugin's `test_nw_diag_decoders` fails at
  d3f8385 (test fixture, log format only); the port test passes.
- `tetris-modemd` is no longer started; `ModemManager.service` (drop-in: after `tetris-modem`) owns the AT and MIPC
  ports. `79-mm-tetris.rules`: one modem object, radio mask 1, `web.vodafone.de`, no speech socket, titan2's
  start-up groups 2 and 3, reject causes and network diagnostics on.
- After a cold boot with nothing typed: `mmcli` registered, home, `vodafone.de`, EDGE, signal 100 %, SIM without
  PIN lock (`unlock retries: sim-pin (3)`). All start-up requests were accepted (RAT 22/128, CALL_DATA_PREFER,
  RADIO_CAPABILITY, ESBP/EIAREG/ECCAUSE, MULTI_SIM_CONFIG, DSBP, DATA_ALLOW).
- `mobile.nmconnection` (NetworkManager, `web.vodafone.de`): `nmcli c up mobile` connected, `wwan0-2`, ping 0 % loss
  (136-362 ms), HTTPS 200. Denial reads `UnlockRequired` and `WwanEnabled` over D-Bus: both are there now.
- LTE: right after radio-on `+CEREG` denied on AcT 13 and AcT 7, reject cause type 0 code 0, CS denied too, while
  `NW_CSCON_IND` stays idle (no RRC connection seen), then 2G. `modem_a` and `modem_b` are byte-identical
  (MOLY.NR17.R1.MP3.RC.MP.V15.3.P16). cmf-mainline had LTE/5G on this phone in India (Jio) with the same stack.

Not checked: Denial's SIM PIN pad (lock screen) and Settings' "Unlock the SIM" dialog need a PIN-locked SIM; the
user turned the lock off. Guesses for LTE, unchecked: the modem refuses locally (no RRC attempt), e.g. a band or
carrier (SBP) setting for this network that Android sets, or an EU-specific RF set; a test of this SIM on LTE under
the stock slot would tell whether this phone gets LTE on Vodafone at all.

### 2026-12-17: registered on Vodafone 2G, mobile data over EDGE; LTE does not attach

Observed (`tetris-0059`, SIM PIN lock turned off by the user, `+CLCK: 0`):
- The card is activated (tried in another phone by the user). LTE: `+CEREG` level 3 shows searching, then denied
  (3) with AcT 13 or not registered (0) with AcT 7, reject cause always 0, `+CEER: 0,NONE`. LTE only
  (`AT+ERAT=3`): searching, then not registered, never denied. Reboots (fresh NVRAM working copy) change nothing.
- 2G only (`AT+ERAT=0`): registered at once, `vodafone.de`, home, EDGE, -57 dBm. So SIM, account and the modem's
  transmitter work; the problem is LTE.
- t2-modemd now sends MIPC `DATA_SET_DATA_ALLOW_REQ` (0x020D) on slot 1 after every radio-on, as titan2's
  ModemManager plugin does (`devices/tetris/modem/0001-*.patch`, applied by `tools/build-modem.sh`): accepted
  (result 0); LTE still fails.
- `/etc/t2-modemd.conf` (`devices/tetris/rootfs/etc`): `data_apn = web.vodafone.de` (the APN list before radio-on now
  carries an internet profile), `init_cmds = AT+ERAT=6,4` (LTE first, 2G fallback; the modem's own `+ERAT: 255,...`
  never fell back).
- `t2-modemd data up`: `wwan0-1` with an address from Vodafone, DNS given, `ping -I wwan0-1 1.1.1.1` answered
  (200-630 ms, 1 of 3-4 lost). Same after a reboot, with nothing typed: registered on 2G at 1 min uptime.
- IMEI: 15 digits, Luhn ok, the same in `+CGSN` and `+EGMR` 7 and 10 (digits not copied). The file server refused the
  modem's restore of `NVD_IMEI/NV01_000` at start (write-protected); guess: the modem's routine check.
- Guesses for LTE, unchecked: something the modem gets under Android that t2-modemd does not send (titan2 saw LTE
  attach through ModemManager with mm-titan2, NR-first RAT 22/128 over MIPC, EFUN), or the LTE RF set (DRDI).

### 2026-12-17: modem through t2-modemd; Vodafone seen, attach still fails (`tetris-0059`)

Observed:
- The AT port hung after `AT+COPS=0`: queue 5 (AT and MIPC) kept 0x210 bytes the modem never read (`queues`:
  `tx r/w 0xcc8/0xed8`), RX and status lines still flowed, CCIF not busy (`ccif_state`: `ap busy: -`), the file
  server still served NVRAM writes (`MR9B_000` every 30-60 s, no errors). Guess: the modem's AT task waits on the
  COPS that neither registers nor fails. Only a reboot cleared it. Do not send `AT+COPS=0` by hand.
- New `tetris-modemd.service` (`devices/tetris/rootfs/etc/systemd/system`): titan2-tools `t2-modemd` (built by
  `tools/build-modem.sh`) after `tetris-modem`. On boot: MIPC session on `wwan0mipc1`, IMS config and APN profiles
  (without internet yet), then radio on. SMS init (`AT+CMGF`, `AT+CNMI`) and `AT+CMOD`/`AT+CMUT` refused.
- The user entered the PIN through `t2-modemd pin`: accepted. SIM network 26202 (Vodafone DE; a brand-new card).
  `AT+COPS=?`: 26202 available (1), 26203 and 26201 forbidden (3). `+CEREG` goes searching / not registered on the
  Vodafone cell, `+CEER: 0,NONE`, Vodafone not put on the forbidden list.
- Guesses, in order: the card is not activated yet; something in the modem set-up (operator config, IMS) is still
  missing. Test: the card in another phone.

### 2026-12-17: SIM unlocked; LTE does not attach (`tetris-0059`)

Observed: the reboot into `0059` left the radio at `+CFUN: 4`, where `AT+CPIN=` answers ERROR (no attempt used,
`+EPINC: 3, 3, 10, 10`). After `AT+CFUN=1` the user entered the PIN: `+CPIN: READY`. `+CSQ` 18-19. `+CEREG`/`+CREG`
go between 2 (searching) and 0 (not registered) on two LTE cells (act 7) for over 5 minutes, also after `AT+COPS=0`;
never 1 or 5. While `AT+COPS=0` runs, the AT port answers only with these status lines, so `AT+CEER` and `AT+CGSN` gave
nothing. Guesses, unchecked: the network rejects the attach (IMEI missing or zero in the modem, read it without
printing it), or the modem lacks its operator config. Also: nothing turns the radio on at boot (`tetris-modem.service`
leaves `CFUN 4`). `/root/at.py` waits only 3 s per command; long commands overlap the next ones.

### 2026-12-17: first night on battery with 7.3 (`tetris-0058`); USB network stalls after sleep; SIM seen

Observed (`/root/night.sh`, one line a minute while awake, run as `cmf-night`):
- Off the cable 2026-12-16 19:47 to 2026-12-17 12:45 (16.95 h): 100 % to 66 %, 4994 to 3317 mAh, so 1676 mAh,
  **99 mA on average**, about 50 h from full. 510 suspends, 12 failed. The logger saw 22 min awake (15 mAh); the
  rest, 16.6 h, was gaps of over 2 min (1662 mAh, 100 mA), which include the short wakes between suspends.
- That is above the 60-70 mA floor measured on 7.2 (`tetris-0053`). Guess, not checked: the wakes (one every 2 min
  on average, each lighting the display) cost the difference. Wake sources not logged; next night logs them.
- No reset all night (uptime 17:40 at the end).
- **USB network dead after the night**: `usb0` up with its address, gadget `configured`, but no frame reached the PC
  (RX counter still, ping to the PC's link-local lost), so the PC got no DHCP lease. Reached the phone over Wi-Fi;
  `echo "" > UDC` then the UDC name again (gadget `phone`) brought it back at once. Not known whether 7.2 did this.
- SIM inserted (by the user, phone running). `+CFUN: 4` at first and `+CPIN?` ERROR; after `AT+CFUN=1`:
  `+ESIMS: 1` (inserted), `+CPIN: SIM PIN`, `+CSQ: 18,99`. The PIN is the user's to enter; radio left on.

### 2026-12-16: Phonewave's early userspace (`tetris-0058`)

Done:
- `tools/build-kernel.sh`: `PHONEWAVE_RAMDISK=FILE` makes Phonewave's shared early userspace (`image/init-boot --ramdisk`,
  legacy LZ4) the built-in initramfs in place of cmf-mainline's. It cannot go in `init_boot` or boot.img's ramdisk:
  the cmf shim swaps in its own DTB, and `/chosen` has no `linux,initrd-*`, so LK's ramdisk never reaches Linux.
- `init-boot` ran on the phone, unchanged: it needs `aarch64-linux-gnu-gcc` (the phone's gcc, linked under that name)
  and the vault's static `busybox` (cmf-mainline's) and `dropbearmulti`. Dropbear 2026.95 was built static on the
  phone with password auth off (`localoptions.h`) and without `-lcrypt` (Arch has no static libcrypt): the rescue
  only takes keys. Both binaries and the ramdisk are in `vault/phonewave/` (not in git).
- Phonewave `image/build --droidloom --published` wrote today's `userdata.img` (4.6 GB) after the cache moved to a
  short path (gpg-agent's socket path was too long under this worktree). Not flashed: `userdata` already holds
  Phonewave's published root from 2026-12-12.

Observed (`tetris-0058`):
- Kernel log: Phonewave's init (`configfs-gadget.phone`, MAC from the codename), "modules of 7.3.7-cmf-wifi-pmic+ from
  /dev/sdc36" (`boot_a`), "root /dev/sdc82, gadget on 11201000.usb0; starting systemd".
- `running`, no failed units, startup 20.8 s. Denial draws its home screen; GPU, Wi-Fi (connected), BT, modem
  (`/dev/wwan0at0`), TEE, fingerprint and haptics devices as on `0057`.

Not done: the rescue path (volume key held, fastboot install) not tried; `devices/tetris/` in Phonewave's layout
(`boot/build-boot.sh`) and perpetua's `devices-build` for tetris are Track C.

### 2026-12-16: Track B kernel on linux-perpetua 7.3 (`tetris-0057`)

Done:
- Branch `tetris/v7.3` in `out/kernel/linux` (worktree `out/kernel/perpetua`): `perpetua-v7.3` (03e189ba5438, Linux
  7.3.7) plus 45 commits, exported to `devices/tetris/perpetua/patches/`. 43 are the cmf-mainline/MT6878 base and our
  0020-0037 cherry-picked from the Track A tree (8d3ae59288f1..51ede1c64c52); 2 were already upstream (pinfunc paths),
  and our mtu3 "sleep with the bus suspended" kept upstream's code (Fei Shao's suspend change covers it). 2 fix-ups:
  one `MTK_CCCI` Kconfig entry, and the aw88261 header (the merge left it empty).
- `KERNEL_BRANCH=tetris/v7.3 tools/build-kernel.sh NNNN` builds it with the same initramfs, DT, tail and image steps.
- Out-of-tree modules on 7.3: connfem imports `IIO_CONSUMER`; gen4m takes the cfg80211 cookie as input (connectivity
  patches 0003, 0004); haptic patch 0002 drops `calc_vm_flag_bits()` (calls the unexported `shmem_file()`); the TEE
  session uses `task_cred_xxx(task, euid)`. All are no-ops on 7.2.

Observed (`tetris-0057`, sha256 `fbb90e27…`, flashed to `boot_a` 17:42, kernel `7.3.7-cmf-wifi-pmic+`):
- Booted in about 20 s to SSH; `systemctl is-system-running` = running, no failed units. Only dmesg error: Bluetooth
  "Failed to read local supported codecs (-95)", as on 7.2.
- Denial draws its home screen; panthor 1.9.0 registers after its 30 s display wait (`renderD128`).
- Wi-Fi connected (scan sees networks), Bluetooth powered, modem FSM `ready` with `/dev/wwan0at0`, one sound card,
  3 IIO devices, FT3519 touch and PMIC keys as input devices, `/dev/mobicore` and `/dev/goodix_fp`, `/dev/aac_richtap`,
  droidloomd running, `cmf-battery` 100 %.
- On the PC port right after boot: battery -470 mA at 4.46 V (the PC port is the known 500 mA limit; not compared
  with 7.2 at the same load).

Not tested yet: sleep on battery, a call, music, camera, fingerprint unlock, GNSS fix, an Android app.

Shortcuts to undo before an upstream pull request (guesses about what upstream needs, not checked with them):
- `mtk-mfg-pmdomain.c` and `drivers/net/wwan/mtk_ccci/` are cmf's versions: perpetua's MT6897 MFG support and its
  MT6877 CCCI driver (ivan, pissarro) are dropped in this branch.
- `mtk-pmic-keys.c` uses cmf's IRQ-driven MT6363 registers instead of perpetua's.

### 2026-12-16: wakes in the night; Denial sleeps 15 s after a quiet wake (patch 0006, no new image)

Observed (journal, 01:00-06:00 on battery, `tetris-0054`): 123 sleeps, median 123 s asleep (none over 5 min), and
after each wake Denial waited a full 60 s idle interval before sleeping again: asleep 59 % of the time. Denial's log
shows only the sleep cycle in those windows, no display power-on: the display stayed dark (the old note "each wake
lights the display" was wrong for this build). `/sys/class/wakeup/*/wakeup_count` are all 0, so the wake source is not
recorded; `pm_debug_messages` is on until the next boot (runtime only) to log it at the next sleep on battery. Android
had about 25 `*_WAKEUP` alarms pending, most from Google Play services (guess: those, plus Wi-Fi, are the wakes).

Done: `denial-cmf/patches/0006` (`refs/denial` branch `cmf`): after a resume, until input arrives or a screen lights,
Denial's suspend interval is at most 15 s (`QUIET_RESUME_SUSPEND`); suspend still needs every screen dark. New unit
test; system-controls' 60 tests pass. CI run 49822224111 failed on the phonewave patches (upstream rewrote
`gpu.rs`'s instance setup and dropped `WALLPAPER_DEPTH_MODELS` for `--models`): both patches redone, the wrapper passes
`--models`. CI run 49824029279: success. Installed `denial 0.7.3-1.15`, `wallpaper-depth 2026.12.16.r4-1.15`; the
running deniald is still the old one until `denial.service` restarts. Restarted 15:59 (user OK): active, no errors.
`wallpaper-depth 2026.12.16.r4-1.15`: `probe 64 64 2` 0 texels wrong; `mask` on a synthetic 512x512 image on llvmpipe
in 125 s (subject 107 s, depth 24 s), rc 0.
Not seen yet: the 15 s quiet wake on battery (the phone was on the charger, where it never sleeps).
After the restart: modem FSM `ready`, AT OK, CFUN 4, `CPIN?` ERROR (no SIM); Bluetooth Powered matches the saved state.
Expected, not measured: asleep about 89 % of a night with the same wakes.

### 2026-12-16: Android location path (`tetris-location`, no new image)

Observed: Droidloom's Android GNSS HAL (`android.hardware.gnss-service.droidloom`, "Droidloom host GNSS (dmail)")
reads `/dev/socket/droidloom/location`, served by the host's `droidloom-devices`, which asks phonewave's modem
service dmail on the system bus (`org.dmail.Location1` at `/org/dmail`). dmail is disabled here (no MediaTek modem
support), so the journal had `droidloom-devices: no location from dmail: ... ServiceUnknown` (15:32) and Android's
gps provider `last location=null`. GeoClue itself answers (`where-am-i`: a location with 25 km accuracy indoors,
not from GNSS); the NMEA socket streams, fix quality 0 indoors.

Done: `devices/tetris/gps/location` (Rust, zbus; `tools/install-location.sh`), `tetris-location.service`: reads
`/run/t2-gnss/nmea.sock` and serves `org.dmail.Location1` (State, Position, Accuracies, Satellites, SatellitesUsed,
SatellitesTracked, Start/Stop) as dmail does. Unit tests on NMEA from the 2026-12-16 GPS test pass. On the phone:
owns `org.dmail`, State `searching`, 0 satellites indoors. Accuracy is HDOP × 5 m (a shortcut, noted in the code).
If dmail ever drives this modem, it takes the name back (the unit conflicts with dmail.service).

Tested (16:0x): Vela Maps (`app.vela`, fine/coarse location granted with `pm grant` for the test) makes Android's
gps provider request `HIGH_ACCURACY`; `droidloom-devices` then reads `org.dmail.Location1` (`GetAll` once a second, no
more "no location from dmail"). Indoors State stays `searching`. End to end with the recorded 12:21 NMEA replayed to
`tetris-location` (in a mount namespace, `/run/t2-gnss` bound over a replay socket): State `fixed`, 16 used, 21
tracked, and Android's gps provider had `last location=Location[gps ...]`. A live outdoor fix in an app is not seen yet.

### 2026-12-16: modem boots (`tetris-0056`): AT port, IMEI, signal; no SIM yet

Observed:
- Why the modem was off: the boot shim (cmf-mainline `boot/lk-modem-diag`) hands the modem LK started to Linux only
  when LK's modem reservations match the kernel's exactly. It reported `modem-reservations-differ` and left
  `mddriver@d180000` at `status = "fail"`. Compared LK's DTB (`vault/phone/lk.dtb`) with the kernel's: only two
  `md_mem_usage` sizes differ, from the Android 14 LK (the reference has an Android 16 LK):
  `0xd4000000` 0x6d50000 (kernel 0x6fa0000) and `0xd0000000` 0x3410000 (kernel 0x34e0000).
- `tetris-0056` = 0055 plus `devices/tetris/cmf-mainline/0013-dts-modem-reservations-android14-lk.patch` (sha256
  `6ad50df6…`). Flashed to `boot_a` 15:20, booted: diagnostic `modem-control-record-forwarded`, node `okay`, FSM
  `state: lk-owned` with 8 `[ok]` start needs, `/sys/class/misc/ccci_{fs,rpc,...}` there.
- `tetris-modem-start` (new; cmf-mainline's `cmf-modem-start` adapted: no `/dev/mem` check, partitions by label,
  our mount layout, no provisioning yet) with titan2-tools' `t2-ccci-fsd`/`t2-ccci-rpcd` (`tools/build-modem.sh`,
  built on the phone): "FS and RPC serving; DRDI mapped", `start write 0, state: ready`, `/dev/wwan0at0` and
  `wwan0mipc0..` appear. As `tetris-modem.service` at boot: same result after a reboot, no failed units, Denial up.
- AT: firmware `MOLY.NR17.R1.MP3.RC.MP.V15.3.P16, 2024/12/09`; `AT+CGSN` gives a valid 15-digit IMEI (not copied
  anywhere); `+CFUN: 4` at start. With `AT+CFUN=1`: `+CSQ: 16,99`, `+CESQ: 29,99,255,255,25,52,…` (LTE RSRP about
  -89 dBm) steady over 60 s; `+CPIN`: SIM not inserted; `+CEREG: 0,0`. Radio set back to `CFUN=4`.
- The NV/calibration partitions (nvdata, nvcfg, protect1/2) and `modem_a` are only read (mounted `ro,noload`) and
  copied to `/run/cmf-modem`; nothing is written to them.

Not tested: sleep with the modem up (the charger was connected, and our kernel does not sleep on a charger:
`cmf-battery: charger connected, no system sleep`). Next with a SIM: `t2-modemd` provisioning (SIM slot select,
data/IMS APNs), ModemManager with the `mtk-ccci` plugin (titan2-tools `mm-titan2`), then calls and SMS.

### 2026-12-16: reset after a GPU loss; Bluetooth drops at each sleep; Bluetooth off kept; GPS has fixes

Observed:
- **Reset 11:13:29.** The phone woke at 11:13:27 from 6.5 min of s2idle. One second later Denial logged
  `Failed to submit command: ErrorDeviceLost` (Vulkan), then the phone reset. The kernel logged nothing about it
  (kernel.printk was 4, so warnings never reached ramoops; `console-ramoops-0` stops at 20 s after boot). Vitals
  before it were calm: soc-max 40 °C, 4.4 GB available, memory PSI 0. The only other GPU error that boot, a panthor
  `job timeout` (deniald) at 09:59:51, also came 53 s after a 9-minute sleep. 13 other sleeps over 4 min were fine,
  so a link to waking is a guess, not shown.
- **Bluetooth drops.** Every `ext_io_disconnected() ... Hands-Free Voice gateway` from bluetoothd falls on a
  `PM: suspend entry`. `hci_suspend_sync()` soft-disconnects all links (reason "remote power off") at each system
  sleep, and the phone sleeps about once a minute.
- **Bluetooth off is not kept.** Denial switches Bluetooth through BlueZ `Adapter1.Powered`; bluetoothd's AutoEnable
  powers the adapter on at each start. rfkill is never used, so systemd-rfkill has nothing to restore.
- **GPS works.** `gps-test.log` (no positions copied here): run 2026-12-16 07:33, about 60 min: first fix after
  45 s, quality 1 (3D) in 1349 of 3613 epochs, up to 21 satellites used. Run 12:21, about 34 min: first fix after
  5 s, 1258 of 2058 epochs with a fix, up to 26 satellites. The two runs of 2026-12-15 (under 1 min each) had none.

Done:
- `etc/sysctl.d/50-tetris-printk.conf`: `kernel.printk = 5 4 1 7`, set live on the phone. Warnings now reach ramoops
  (about 630 kernel lines an hour), so the next reset leaves its last hours in `/var/lib/systemd/pstore`.
- Kernel patch `0037-Bluetooth-hci_vhci-keep-connections-through-system-s.patch`: `HCI_QUIRK_NO_SUSPEND_NOTIFIER` on
  hci_vhci (our Bluetooth is the userspace stpbt bridge on hci_vhci; the controller stays powered in s2idle).
  Built as `tetris-0055` (sha256 `ec81e447…`). **Not flashed:** the user asked for no restarts while the phone is
  being recorded. Untested.
- `tetris-btpower` (service, enabled and running on the phone): records each Powered change in
  `/var/lib/tetris/bt-powered`; when hci0 appears it sets the recorded state and, for 8 s, overrides AutoEnable.
  Signal format checked against a real PropertiesChanged; turning Bluetooth off, then restarting, is not tested yet.

Flashed 15:08 with the user's OK (dd to boot_a, read back `ec81e447…`, sysrq reboot). Before it, Bluetooth was
turned off over D-Bus (`bt-powered` = off). After boot: Bluetooth stayed off (tetris-btpower: "Bluetooth off as last
left", Powered false); turned on again, `bt-powered` = on. denial, cmf-bluetooth, bluetooth, tetris-watch, tetris-lmk
active; no failed units; kernel.printk 5 4 1 7.
Not seen yet: earbuds staying connected through sleeps (none connected; the phone did not sleep in the first 5 min).
Check: after a sleep, bluetoothd logs no "Controller resume" and the kernel no `btmtk_pm_notifier`, and earbuds stay
up. On the next reset read `/var/lib/systemd/pstore/`.

### 2026-12-15: accent back to orange; logs for a 7-day run (no new image)

- Accent: Style (CMF) → Accent colour was on "From wallpaper", so Denial's accent was the photo's yellow
  (0xFFFFE962). It is set to "Orange" now, and Denial's `customAccentColor` is 0xFFFF6A13 (seen in settings.json).
  The user does not want a setting of ours for this: Denial's own accent setting is enough. A try at one was undone
  and the shell rebuilt without it.
- Journal: about 34,000 lines in the first 20 min after boot, mostly t2-gnssd and kernel Wi-Fi lines. 200 MB held only
  about a day. `SystemMaxUse` and `tetris-journal-trim` are now 2 GB (71 GB free on root). Seen:
  `systemd-analyze cat-config` shows 2G after a journald restart.
- `tetris-watch` also writes its vitals line to `/var/log/tetris/vitals-YYYYMMDD.log` and keeps 14 days of them.
  Seen: the first line written.
- The user runs the 24 h and 7-day tests with these logs; read them afterwards.

### 2026-12-15: Denial froze opening an Android app (GPU reclaim dead-lock); tetris-lmk, tetris-watch; GPS LNA test (no new image)

QR: the user scanned a code on screen with the Camera: works.

Freeze, seen: the user opened Vela Maps (Android) and Denial froze; ssh still worked. Evidence was copied off the
phone (vault/hang/, not in git) and the phone was rebooted.
- deniald's main thread is stuck in `drm_atomic_helper_swap_state`, and the commit worker is in
  `drm_atomic_helper_wait_for_fences`. deniald logged "KMS presentation stopped making progress".
- Seven `panthor-csf-sched` workers sit in `queue_run_job+0xc8`. `tick_work+0xac`, `process_fw_events_work` and
  `panthor_group_destroy` are stuck there too. All of these are `mutex_lock` (checked in panthor_sched.o), the
  first one being `sched->lock`.
- kswapd and the app's RenderThread are in `panthor_gem_shrinker_scan` → `panthor_gem_try_evict`, waiting on GPU
  fences. RenderThread came from `panthor_ioctl_vm_bind` → `panthor_gem_pin` → page allocation → reclaim.
- Memory: swap 2.2 of 3.4 GB used, memory PSI some 78 % and full 70 %. 40-odd cached Android processes were resident.
  Every Android process had `oom_score_adj` 0: Droidloom's `droidloom-lmkd-compat` answers Android's lmkd socket but
  kills nothing.
- Guess, not proven: the thread holding `sched->lock` was itself in reclaim (`tick_work` → `panthor_vm_active` takes
  `vm->op_lock` and `gem_lru_mutex`). It would not show in D, and only D threads were recorded. Reclaim waits on GPU
  fences, which can't be signalled while `sched->lock` is held. The panthor shrinker is new in 7.2.

New, `devices/tetris/rootfs` (installed with `tools/install-rootfs.sh`, enabled):
- `tetris-lmk` (root) does lmkd's job. A PSI trigger fires at 150 ms of memory stall per 1 s, or when MemAvailable
  drops below 900 MB. It reads Android's ranking (`dumpsys activity lru` over adb as tay) and kills the least recently
  used `cch` (cached) processes, up to 4 a round. It never kills fg, vis, svc or persistent processes. Every minute it
  writes the ranks into `oom_score_adj` (cch 900 … pers -800). Seen: dry run, 39 ranked and 34 cached; Play Store at
  900 afterwards. Not seen: a kill under real pressure.
- `tetris-watch` (root) writes a `vitals` line to the journal every minute: temperatures, CPU clocks, memory, PSI and
  load. It makes a snapshot in `/var/log/tetris/hang-*` on either trigger: a thread in D across three 10 s checks
  (Kinibi's `tee_irq_bh`, always in D, is ignored), or deniald's stall line. The snapshot holds every thread's stack
  including R and S threads, sysrq-l CPU backtraces, meminfo, PSI, ps, the journal and Android's ranks. It keeps 20
  snapshots, at most one per 10 min.
- `systemd-pstore` is enabled: ramoops of the boot before a reset is copied to `/var/lib/systemd/pstore`. Seen: the
  frozen boot's console-ramoops-0 there after the reboot.
- PSI trigger: the kernel overwrites the write's last byte, so the string needs a trailing NUL. Without it the window
  became 100 ms and the write failed with EINVAL.
- Next: if it freezes again, read the snapshot's R and S stacks for the `sched->lock` holder. A kernel with
  `CONFIG_DETECT_HUNG_TASK` would also print blocked tasks into ramoops.

GPS, seen:
- GPIO143/144 are in mode 7 (`MBISTREADEN_TRIGGER`/`MBISTWRITEEN_TRIGGER`); mode 2 is `GPS_L1/L5_ELNA_EN`.
  Neither the stock DT (vendor_boot_a, dtbo_a, read on 2026-12-15 into vault/phone/stock) nor stock conninfra
  (it sets only GPIO_MODE21/22, the A-die pins) sets them. i2c9, the pins' other use, is disabled in stock.
- Both were driven high with `gpioset` for 40 s with the receiver running. PMTKAGC stayed within the run-to-run drift:
  baseline 2537/5797, LNA lines high 2790/5764, released 3302/6162. No satellites in any run (indoors).
- Guess: these pins are not what's missing. The longest open-sky log so far is 68 s, too short for a cold start with
  no network help. Next: a 15 min run under open sky with Settings → Tests (CMF) → GPS test.

### 2026-12-15: QR codes in the Camera, App drawer with every app and a search (no new image)

- Camera: `devices/tetris/apps/camera-qr.patch` on Denial's Camera (denial-apps), built and installed by
  `tools/install-camera.sh` as `/usr/local/bin/denial-camera` (launcher entry in `/usr/local/share/applications`).
  Every 300 ms a preview frame goes, in grey, to a thread that runs `rqrr` (crate fetched with the owner's OK); a code
  shows as a chip over the bottom of the preview for 8 s: a link opens on a tap, any other text is copied.
  `denial-camera --scan PHOTO.jpg` prints the codes in a photo; the install checks it on a generated code (passed).
  Not seen: a real code in front of the camera, the chip, opening a link.
- App drawer (upstream behaviour): it listed only apps with a place on home, so with "New apps on home" off every
  app installed later (Calculator, Contacts, Notes, Recorder, Weather, Assistant) was nowhere. The fork now lists every
  installed app (read when the drawer opens) plus those on home, and has a search field (name contains the text; Go
  opens the first match).
- Shell keyboard: it sends keys through the compositor to the focused window, so a text field of the shell itself got
  nothing (owner: "typing doesnt work at all"). `tetrisTypeHere` in the fork's `shell_osk_host.dart` now types text,
  space, backspace, word replacement and Enter into a focused shell field; other keys are dropped there. The field
  also ignores taps outside it (a key tap counted as one and took the focus).
- The drawer's glass broke into steps when the keyboard came up (owner saw it); while the search has the focus the
  drawer is a plain dark sheet (alpha 0.92) instead.
- Seen on the phone: all apps in the drawer; typing "cal" shows Calculator, Calendar, Calls; backspace; the field
  under the status bar. Not seen: Go opening the first result, folder rename typing.

### 2026-12-15: Assistant as a voice sheet, left-edge bar, Android control (no new image)

- Launched (launcher or the new bottom-left pill) it is a bottom sheet, not a window: an Overlay layer named
  `dev.denial.tetris-assistant` (the phone shell draws only `dev.denial.*` overlay layers, as a modal system overlay
  centred between status bar and bottom). The surface fills that band (1460 app units: measured, 1 unit draws as
  0.784 shell units, not APP_ZOOM 0.9); the sheet is its bottom 640, the rest is see-through and a tap there closes.
  It slides up on open and down on close (X, tap above, Back, pull down past a quarter or a flick). Touch drags
  arrive as `ScrollEvent`s with `source: Touch` (not mouse moves); the pull listens on the whole surface, as the
  sheet moving away from the finger's start sent the rest of the gesture to the area above.
- It listens at once on open (a second launch while open listens again). Orb: 13×13 accent dots, a ring at rest,
  swelling with the voice, a sweep while thinking, ripples while speaking. Model pill (Sonnet / Haiku / Opus,
  `--model`, kept in `~/.local/share/tetris-assistant/model`), speaker toggle (spoken answers on/off, kept in
  `voice`), expand to the full chat.
- Spoken answers: Piper (`/opt/tetris-tts`, en_US-lessac-medium and de_DE-thorsten-medium; German picked from
  umlauts or common words). One Piper process per answer fed a sentence at a time into one `pw-cat` (`--sentence_silence
  0.12`); a process per sentence had left a long pause after every full stop (owner's report). Listening stops after
  1.2 s of quiet.
- Shell fork (`fork.py`): no frosted card behind the assistant's overlay (the band showed as a dark box); the
  bottom-left pill mirrors the keyboard's bottom-right one, a swipe up from it starts `tetris-assistant`; the edge
  light runs up both sides when the assistant's overlay appears (Style (CMF) → Edge light for the Assistant, on).
- `tetris-do` grew Android control through adb (tay can reach `10.177.0.2:5555`): `android open APP [LINK]`
  (discord = Revenge, whatsapp, telegram, signal, youtube, ytmusic, tiktok, calendar, browser), `android screen`
  (uiautomator dump as "x y [button|field] text" lines), `tap`, `type`, `key`, `swipe`; `music` media keys and
  `now`; `music search` (YT Music search link); `web QUERY` (Google in Firefox); `link URL`. Banking, Bitwarden,
  stores, Android settings and the patcher apps are refused (any of their nodes in the dump stops the command).
  phone.md: say recipient and text and wait for a yes before Send or a call; never answer permission prompts.
- Seen on the phone: the sheet at the bottom over YT Music with the dim above; X and tap-above close it; a long
  pull closes it, a short one springs back; the edge light at open; listening state at open; `tetris-do --selftest`.
  YT Music opened from `droidloomctl launch` with a link; the play-from-search intent opened it but did not play.
- Not seen: a spoken request answered aloud in this build (the owner tests by voice), the gapless speech,
  `android screen`/`tap` on a real app, a Discord message, `music` keys, the slide-in frames (only the end state).
- Cellular calls still do not work (modem); "call" can only mean a Discord/WhatsApp/Telegram call.

### 2026-12-15: Assistant, Claude Code on the phone (no new image)

- `tetris-assistant` (GPUI, `devices/tetris/assistant/`, `tools/install-assistant.sh`): a chat that runs
  `~/.local/bin/claude -p` (Claude Code 2.1.346, installed as tay) per turn with `--output-format stream-json
  --include-partial-messages`, streams the reply into the chat and shows each tool call as a `›` line. The first
  turn uses `--session-id`, later ones `--resume`; the id is kept in `~/.local/share/tetris-assistant/session` once
  Claude answered, the chat in `chat.json` there. New chat starts a new id. Send turns into Stop while a turn runs.
- What Claude may do: `--allowedTools "Bash(tetris-do:*)" WebSearch WebFetch`, Edit/Write denied, cwd an empty
  folder. `tetris-do` (rootfs `/usr/local/bin`) is the whole list of phone actions: battery, torch on [%]/off,
  alarm list/add/off, timer, note, notes, contact, open APP [ARG] (Calls and Messages only open with the number,
  nothing is sent), volume. Its instructions are `/usr/local/share/tetris-assistant/phone.md`
  (`--append-system-prompt`).
- Mic button: `pw-record` 16 kHz mono while on; on stop whisper.cpp (`/opt/tetris-transcribe`, small q8) writes
  it down and the text is sent.
- Not signed in: the reply says so and a Sign in button opens kitty with `claude auth login`. The owner signed in
  themself (2026-12-15).
- Observed on the phone (VNC taps and typing): not signed in showed the Sign in card; a first turn that failed
  left its session id taken (`Session ID … is already in use`), fixed by taking a new id after a failed first
  turn (that path not seen again since). Signed in: "Torch on" ran `tetris-do torch on`, the torch helper said
  on; "Turn it off again" (resumed session) turned it off; "Set a timer for 2 minutes" ran `tetris-do timer 120`;
  "Run ls in my home folder" was declined in words. The mic recorded and whisper wrote 2 s of room noise as a
  sentence and sent it. `tetris-do battery` read the wrong sysfs name first, now it finds the Battery supply.
- Not seen: a spoken request (only noise), alarm add, note, contact, open, web search, Stop mid-turn, the reply
  scrolling past a screen, finger taps. Not tested: whether `--allowedTools` blocks a chained command
  (`tetris-do x; other`); Claude declined from the prompt before reaching it.
- My mistake: while relaunching, a tap landed on the old window's Sign in and started `claude auth login`. I
  stopped taking screenshots and touched nothing until the owner had signed in.

### 2026-12-15: Gallery › Wallpaper › Both, home follows at once (no new image)

- Tried Gallery › Wallpaper › Both with a test picture: settings got `lockScreen.wallpaper` = the picture and
  `tetris_home.wallpaper` = lock, but home and the accent kept the old photo for about 4 minutes, until the depth
  mask was done. Two causes: home took its photo from `lock-mask.json` (only written when the mask is done), and
  two mask jobs ran at once (the Gallery started one, the shell's WallpaperDepth another on the setting change).
- Fix: home's photo is the `lockScreen.wallpaper` setting, loaded at once; the mask is used only when
  `lock-mask.json` names that photo. The Gallery no longer starts its own mask job.
- Seen after the fix: a second test picture as Both, home and the accent (blue) changed within about 4 s, one mask
  job running. The corgi set back the same way; all three settings and `~/.local/state/denial/wallpaper` as
  before; test pictures deleted. Lock screen alone not tried by eye (it is Denial's own setting).
- Settings › Style (CMF) seen with both Weather switches and Torch brightness.
- Keyboard on focus (audit item 8) left as is: deniald shows the panel only for a text-input enable that follows a
  touch on that client (`touch_authorized` in `wayland_frontend/text_input.rs`), on purpose; a tap that opens a
  field still raises it.

### 2026-12-15: alarm labels, torch brightness (no new image)

- Clock: the alarm editor has a Label field (Denial's text field), saved as it is typed; the list shows
  "Once · Gym", the helper already put the label on the ringing screen. The tab bar is hidden in the editor
  (it floated over the Sound chips above the keyboard). Seen: typed label saved to alarms.json, shown in the list,
  back in the field after reopening. Not seen: a labelled alarm actually ringing.
- Torch: Style (CMF) → Torch brightness (10 to 100 %, 50 % = the old fixed code 0x30); the tile sends
  `on PERCENT`, tetris-torch maps 100 % to code 0x60 (about 135 mA a LED) and changes the level while on. Seen
  through the tile: 80 % gave register 0x05 = 0x4d; moving the slider to 30 % while on gave 0x1d; off gave 0x80.
  The light itself still not seen by eye.
- Mistake: I removed every directory in `~tay/.local/state/denial/plugins/candidates` after the build, the live
  one included (deniald mapped a deleted libapp.so). Rebuilt at once with install-keyboard.sh; the shell now maps
  the new build. Only remove candidates deniald does not map.

### 2026-12-15: one Gallery window (no new image)

- `tetris-gallery` now runs once: the first owns `dev.tetris.Gallery` on the session bus (`gallery/app/src/
  instance.rs`, Calls' pattern), a later start (screenshot preview, launcher) sends its arguments, made absolute,
  and its activation token, then exits. The running window shows the file and is raised. An open editor is kept:
  the window only comes forward.
- Observed: Gallery open on the grid, then `tetris-gallery /tmp/gtest.png`: one process, the window shows the
  test picture. Not seen: raising it from behind another app, the screenshot preview's own tap.

### 2026-12-15: Contacts app (no new image)

- `devices/tetris/contacts/app` (`tetris-contacts`, `tools/install-contacts.sh`; self-test passes on the phone).
  Reads `.vcf` in `~/.local/share/contacts` and one folder down (denial-contacts' layout, so vdirsyncer
  collections work), files with several cards included. New contacts: `<UID>.vcf`, vCard 3.0. Editing rewrites
  FN, N, TEL and EMAIL of that card only; other lines (PHOTO, ADR, UID, VERSION) stay.
- Call and message buttons run `/usr/lib/denial-apps/calls NUMBER` and `.../messages NUMBER`, which hand the
  number to a running window over D-Bus. Calls opens the keypad with it; nothing is dialled.
- Observed: the Back to the list re-reads the folder (a file changed by hand showed after Back). Typing tests
  used a new `vkey.py` (VNC key events, in the session scratchpad): `+` and `@` do not come through it with the
  German keymap, so those were fixed in the file by hand.
- Test contact deleted, also from the trash.

### 2026-12-15: storage clean-up (no new image)

- `/` was 46 GB used. With the user's OK deleted: 80 old shell plugin copies in
  `~tay/.local/state/denial/plugins/candidates` (11 GB, one per plugin build; kept the one deniald maps), the
  pacman cache (2.9 GB), `/root/b` (an old build dir), Steam's Gravity Wars with its 918 MB shader cache. Now 31 GB.
- Journal copied to `vault/journal-tetris-2026-12-15` on the PC (13 to 15 Dec, readable with
  `journalctl --directory`), then trimmed from 1.7 GB to 169 MB. `journald.conf.d/50-tetris-size.conf` caps it at
  200 MB; `tetris-journal-trim.timer` also vacuums daily to 200 MB and two weeks.
- Each plugin build adds about 140 MB in `candidates`; Denial does not remove old ones. Clear them after a run of
  keyboard builds.

### 2026-12-15: Transcription with speakers (no new image)

- On the phone in `/opt/tetris-transcribe` (not in git, about 410 MB), downloaded with the user's OK:
  `whisper-cli` cross-built from whisper.cpp v1.9.6 (`out/whisper.cpp`, toolchain file `out/whisper-tc.cmake`:
  `out/rust/aarch64-cc` plus the sysroot's libstdc++ include dirs; `-DGGML_NATIVE=OFF
  -DGGML_CPU_ARM_ARCH=armv8.2-a+dotprod+fp16 -DGGML_OPENMP=OFF -DBUILD_SHARED_LIBS=OFF`);
  `models/ggml-small-q8_0.bin` (huggingface ggerganov/whisper.cpp); sherpa-onnx v2.0.4
  `linux-aarch64-shared-cpu` release; `models/sherpa-onnx-pyannote-segmentation-3-0`; `models/campplus-en.onnx`
  (3dspeaker campplus voxceleb 16k).
- `rootfs/usr/local/bin/tetris-transcribe AUDIO` writes `AUDIO.txt` ("Speaker N · m:ss" turns; plain text for one
  speaker). Words get the speaker whose turn holds the middle of their whisper token.
- Observed: 16 s sample: whisper 2.5 s-ish, diarization 2.5 s. 54 s sample (`3-two-speakers-en.wav` from the
  sherpa release): whole run 45 s with 4 threads; whisper alone 22 s (4 threads) or 20 s (8). Cluster threshold
  0.9 heard one speaker on the 16 s file, 0.5 made three of two on the 54 s file, 0.7 got both right.
- Recorder: tapping a row opens it (delete, Transcribe, then the transcript), and it stays open after playback.
  Deleting also moves the `.txt` to the trash. Transcribe runs at nice 10.

### 2026-12-15: Recorder app (no new image)

- `devices/tetris/recorder/app` (`tetris-recorder`, installed by `tools/install-recorder.sh`, self-test passes on
  the phone). Opus files in `~/Music/Recordings`, named by start time; duration read from the last Ogg page.
- Found: `pw-record ... -` without `--raw` writes a Sun/AU file (`.snd` header, big-endian) to stdout. Read as
  s16le it is loud noise (first test: mean -10 dB, peak 0 dB in a quiet room). With `--raw`: room at about -53 dB
  RMS. The meter maps -60..-15 dB RMS to empty..full.
- Observed by VNC taps: record, meter, pause (time holds, meter goes dim), resume, stop, the row appears; play
  (pw-play), pause (pw-play in state T from SIGSTOP), resume, plays to the end and the row resets; delete moves
  the file to the trash. Test recordings deleted from the trash afterwards.
- Not seen: finger taps, a recording of speech, closing the app from the switcher while recording (should stop
  and keep the file).

### 2026-12-15: GPUI frame rate and CPU clock (no new image)

- Lead (user, from Denial's chat): on msm, Wayland apps send no frame deadlines, so the GPU stays slow and GPUI apps
  fall from 120 to 60 Hz. Checked here with a throwaway GPUI probe (not committed): rows that move every frame,
  frame intervals printed every 2 s. The panel runs at 120 Hz (`1080x2400` mode, 120 in the DRM state).
- Observed, probe re-shaping 40 rows of text every frame: 60 fps (16.8 ms every frame), GPU about 400 MHz, big
  cores (policy4, 4-7, 2.5 GHz max) at 1.1 GHz, main thread about 66% of a core. GPU pinned at 1047 MHz
  (devfreq min_freq): still 60. Big cores pinned at 2.5 GHz (scaling_min_freq): 119 fps. Pinning to cores 4-7 alone:
  60. uclamp.min on the probe's cgroup: 0, 30, 45, 60, 75 give 60 fps; 90 gives 116; max gives 120.
- Observed, the same probe with fixed text (as a list scroll, text shaped once): 120 fps at uclamp 0.
- So here the limit is schedutil, not the GPU: one render thread that sleeps until vsync half the time looks light,
  the big cores stay low, and heavy frames take two refreshes. GPU devfreq (panthor, simple_ondemand, 265 to
  1047 MHz) kept up. Whether panthor honours fence deadlines was not checked (not needed for this).
- Fix: `tetris-boost` (rootfs, root service, inotify on user@1000's app.slice) sets `cpu.uclamp.min` 90 on each
  `denial-*.scope` and opens the parents to `max`; `/etc/systemd/user/denial-.scope.d/50-tetris-cpu.conf`
  (CPUWeight=100) makes systemd enable `cpu` below app.slice (it had only memory and pids, so scopes had no
  `cpu.uclamp.min`). Seen: Settings' and a newly opened Clock's scope at 90.00, services (callaudio) at 0.
  Clock open: big cores mostly 600/1600 MHz with or without it, about 0% CPU. Off: `systemctl disable --now
  tetris-boost`.

### 2026-12-15: Torch tile (no new image)

- Stock DT (`vault/phone/lk.dtb`): `lm3644@63` under `i2c6` (11e01000), pinctrl hwen-high/low on pinmux 0x9b00
  (GPIO 155) and 0x9700 (GPIO 151). No flash LED driver in our kernel; none needed.
- Observed: with both GPIOs held high (`gpioset -c gpiochip0 151=1 155=1`), `i2cget -y 6 0x63` answers; ID register
  0x0C reads 0x3a (not TI's 0x02/0x04: a pin-compatible part, guess). Writing 0x05/0x06 (torch code) and 0x01=0x8b
  (both LEDs, torch) is taken back as written; flags 0x0A/0x0B stay 0. `i2cdetect -r` does not list the chip.
- `devices/tetris/rootfs`: `usr/local/bin/tetris-torch`, `tetris-torch.socket` (+ sockets.target.wants) and
  `.service`; installed by copying those files only. Tile in `tetris_lock.dart`, registered by fork.py (kb66).
- Seen: tile toggles the chip (0x8b/0x80) and shows on/off. One VNC tap right after opening the shade did nothing
  (a test artifact, guess). Not seen: the LED lit, by eye.
- GPU note (from the user, 2026-12-15): Wayland apps send no frame deadlines, so on msm the GPU clock stays low for
  GPUI apps. This phone runs panthor with devfreq `simple_ondemand` (265 to 1047 MHz); whether panthor uses
  deadlines is not checked (our kernel source is not on this machine).

### 2026-12-15: Notes formatting (no new image)

- `devices/tetris/notes/app/src/md.rs`: format bar edits, list continuation, Markdown to blocks; self-test.
- Observed: `TextInput`'s `replace_and_mark_text_in_range` + `unmark_text` (EntityInputHandler) set text and the
  cursor from outside, no Denial patch. Enter is told apart by comparing the text with the last seen one.
  The UI font (Maerz) has no italic face; GPUI draws `FontStyle::Italic` upright, so italic is also accent-coloured.
- An `md::Styled` import shadowed gpui's `Styled` trait (42 "no method" errors); use `md::Styled` by path.

### 2026-12-15: Notes app (no new image)

- `tetris-notes` (`devices/tetris/notes/app`, `tools/install-notes.sh`, same build path as Weather); self-test on the
  phone passes (titles, dates, file names, trash).
- Observed: a TextInput made with a very large `lines` inside a flex_1/min_h_0 box fills the box and scrolls inside
  it; with Denial's keyboard up the window shrinks and the page stays above it. Test note and its trash entry removed.
- Not seen: closing the window from the switcher mid-typing (saves through `on_window_should_close`), the drawer's dot
  icon for Notes (icons.py cmf ran).

### 2026-12-15: Weather places, rain view, less redrawing (no new image)

- Places, search (Open-Meteo geocoding), page dots, swipe between places; dot-matrix temperature and moving glyph
  behind `tetris_weather.dot_digits` / `tetris_weather.animate` (Style (CMF) rows, plugin rebuilt); Rain island.
- Observed: Denial's keyboard opens when a GPUI TextInput gets focus. Göttingen's "0%" was correct (Open-Meteo: 0
  for 48 h); the 80% today came from 00:00. GPUI turns touch pans into scroll events and a vertical-only scroller
  maps sideways deltas to vertical unless `restrict_scroll_to_axis()`; that made a sideways swipe scroll the page.
  Any `cx.notify()` redraws the whole window: a 150 ms glyph tick cost 35% of a core; now 0% when the frame is still.
- Swipe by finger: works (user, 2026-12-15). Moving weather (rain, sun) still
  redraws the window about 7 times a second while it shows. Test place Tokyo is in the user's places.json.

### 2026-12-15: Weather app (no new image)

- `tetris-weather` (`devices/tetris/weather/app`, `tools/install-weather.sh`), same build path as the Calculator,
  self-test on the phone passes. Uses ureq (already in the Settings workspace) for Open-Meteo; place from weatherd's
  `~/.cache/weatherd/cache.json` `places["DE:göttingen"]`, else Open-Meteo geocoding.
- Seen: live forecast for Göttingen, dot glyphs, week list with range bars, details, page scroll, the hour row
  scrolling sideways (GPUI measures scroll range from direct children), °F/mph and geocoding (Berlin) and the
  no-city message in a throwaway HOME. Note: `pkill -f /usr/local/bin/x` inside an ssh command kills that ssh
  shell too; use `pkill -x`.

### 2026-12-15: Calculator; drawer icons build on their own dots (no new image)

- Calculator: new GPUI app `tetris-calculator` (`devices/tetris/calculator/app`, installed by
  `tools/install-calculator.sh`, which builds it in the denial-apps Settings workspace and runs `--selftest` on the
  phone first). Seen on the phone: it opens, the dot icon is made by icons.py, 12+3×4 gives 24 live and after =.
  Not tried on the phone yet: parentheses, ±, the ÷ 0 message (covered by the self-test only).
- Drawer build animation: masks now on the icon's real dot grid (bold or fine), tile and name fade in; tint applied
  with `ImageFiltered` under the mask (`ColorFiltered` there was dropped: icons orange until the end). Seen in a
  wf-recorder video: whole dots, accent colour throughout.
- Commits: see git log after a695a2d/f9aafe0.

### 2026-12-15: one wallpaper setting, home editor panel, Set as wallpaper (no new image)

Audit in `docs/AUDIT-2026-12-15.md`. Changes:
- Home clock (CMF) › Wallpaper (`plugins["tetris_home.wallpaper"]`): `dots`, `lock` (the lock photo with depth;
  replaces the Photo with depth switch, which `tools/install-keyboard.sh` moves over once) or `picture` (Denial's own
  wallpaper from `~/.local/state/denial/wallpaper`). Plugin options are flat keys under `plugins`, not nested.
- `tetris-dots` reads that key at start and on every settings read, and exits unless it is `dots`;
  `tetris-dots.path` (PathChanged on settings.json) starts it again.
- Home widgets: `plugins["tetris_home.widgets"]`, a comma list (`-` for none). Empty means the older Widget choice and
  Now playing switch.
- `TetrisHomeEditorPanel` sits above Done in home's edit mode (fork.py patch of `home_page_editor.dart`).
- Gallery `src/wallpaper.rs`: Home writes the wallpaper state file and sets `picture`; Lock writes
  `lockScreen.wallpaper` through deniald's control socket (`settings.document.get`/`apply`) and makes the depth mask;
  Both also sets `lock`. Pictures outside `~/Pictures/Wallpapers` are copied there.
- The home depth cut-out is not drawn inside a FittedBox (the edit-mode page cards): their paint layer is reused, so a
  paint-time check never ran.
- `icons.py`: `WHITE_GLYPH` (Steam): the glyph is the icon's white part.

Seen: all wallpaper choices, the widget list edits, the Gallery's Wallpaper › Home on a generated test picture
(removed afterwards, state restored), the editor preview, the depth effect on home after Done, Steam's icon.
Not tried: Gallery › Lock screen and Both. Guess, not checked: Denial's compositor raises the keyboard only after a tap
on a focused field, so a programmatic focus (GPUI enables text-input-v3) does not show it.

### 2026-12-15: quick replies for Android notifications (no new image)

Droidloom's notification bridge (its SystemUI.apk, `NotificationBridge`) forwards actions but skips
any whose `getRemoteInputs()` is non-null, so Denial never sees a Reply action. Our own pieces:
- `devices/tetris/reply/android`: app `dev.tetris.reply` (Java, built by `build.sh` with the SDK's javac/d8/aapt2,
  signed with `vault/keys/tetris-android.jks`). Its NotificationListenerService writes every shown
  notification with a free-text reply field to `files/replyable.json` (key, package, app label, title,
  conversation). Its receiver (not exported) fills the RemoteInput and fires the action; `--ez test true`
  posts a test notification that answers itself ("You replied: ...").
- `tetris-reply.service` (root, `tetris-reply-helper.py`): copies that list to
  `/run/user/1000/tetris-reply/replyable.json` and takes `{"key","text"}` lines on
  `/run/user/1000/tetris-reply/sock` (tay, 0600), passed to `am broadcast` without a shell.
- Shell: `TetrisQuickReply` puts a Reply field under each matching card (same app label and title or
  conversation title), heads-up and history, not on the lock screen. Denial's `openEdgePanel` closes
  the shade when the keyboard opens; fork.py keeps the shade while the reply field has focus
  (`tetrisShadeTyping`). Switch: Style (CMF) → Quick replies.
- Installed with `tools/install-reply.sh`. Notification access for the app was granted with the user's
  OK: `cmd notification allow_listener dev.tetris.reply/dev.tetris.reply.ReplyListener`.

Seen at 15:27 (DND off for the test, back on after): one tap on the field opened the keyboard over the
shade, "hi" + Send, the helper logged `reply request: ok`, the card changed to "You replied: hi".
Not tested with a real chat app (WhatsApp etc.): those match by app label and title.

### 2026-12-15: lag fix, idle loops stop after 12 s (no new image)

The user: "getting real laggy here and there". Measured deniald CPU on an idle home screen (utime+stime
over 5 s): 56 % with the month widget, 31 % without it, 6-7 % with Style (CMF) → Dot animations off.
Each loop (weather icon 8/s, charging battery 4/s, unread dots 10/s, the new widget 8/s) redraws the
whole shell, about 3 % CPU per frame a second. Slowing the loops did not help (still 55 %). Now every
idle loop (`_burst`) plays for 12 s when its widget appears, then stops; the music visualiser runs
only while it shows. Measured after: 6 % idle, animations on. Also seen: 1.8 GB of 3.5 GB swap in
use (Droidloom), which may cause the remaining hitches; not looked into.

### 2026-12-15: dot home widgets, top edge fix, vibration back on (no new image)

**Widgets.** Home clock (CMF) → Widget puts a dot card under the home clock: Month (days gone dim,
today in the accent, blinking), Day (96 quarter hours), Year (days as 53 weeks × 7), Battery (25
dots, an accent wave runs along while charging), Music (a 24-column visualiser while something plays;
the bars are made up, there is no audio tap), or None. The card is 55 % black so faint dots read over a
photo. Seen at 15:00-15:03: month (December 2026, 15th in yellow), day "TODAY 63%", year "2026 95%",
battery "100% CHARGING" with the wave. Not seen: Music (nothing playing).

**Top edge.** The user's photo showed a bright line along the top edge. Seen in screenshots: rows 0-1
were bare wallpaper (176,165,97) under the status band (62,59,35 from row 2). Cause: Denial's
`BurnInShift` moves the status bar, our band with it. The band now reaches 8 px past every side; after
it rows 0-2 read 72,68,40.

**Vibration back on** (the user asked; it was turned off on 2026-12-14): Android `vibrate_on`,
`haptic_feedback_enabled`, `vibrate_when_ringing` 1 and every `*_vibration_intensity` 2 (inside
Droidloom, `nsenter` into system_server); Denial `sound/vibration`, `sound/keyboardVibration`,
`sound/swipeVibration` true. Not felt yet.

### 2026-12-15: our own sounds (no new image)

devices/tetris/rice/sounds.py (stdlib only) writes six short dot sounds: notify-dots, -chime,
-cascade, -pulse, charge-rise, -sweep; tools/install-rice.sh now builds and installs them to
~/.local/share/tetris-rice/sounds (copied by hand this time). Style (CMF) → Notification sound /
Charging sound pick one or Off; the shell plays it with `pw-play --media-role Notification` on the
edge-light triggers, never in Do Not Disturb. Seen: a test notification (DND off for it, back on)
started `pw-play ... notify-dots.wav`. Not heard: the speaker volume is the user's 0. No ringtones:
calls are on hold.

### 2026-12-15: edge lights (no new image)

`TetrisEdgeLights` sits over everything in denial_shell.dart (after the screenshot flash). A new
unread notification (newest history sequence grew; not in Do Not Disturb) breathes the screen edge
twice in the accent colour (1.8 s); the charger going in runs light up both sides from the bottom
middle to the top, then fades (1.5 s). Switches: Style (CMF) → Edge light for notifications / for
charging. Seen at 14:51 (DND turned off for the test and back on; notification sent with gdbus, the
phone has no notify-send): a yellow glow round the whole rounded screen edge with the banner.
Not seen: the charging run (needs the cable replugged).

### 2026-12-15: home depth hidden while swiping pages (no new image)

The user: swiping home pages moved the corgi's head. The subject cut is painted inside the clock tile,
whose cached picture the page view slides, so a copy of the head travelled with the clock. At the
user's request (simple fix): the cut is hidden while the page scrolls (`isScrollingNotifier`) and
comes back when it settles. Seen at 14:48: mid-swipe the ear is behind the weather text, after it in
front again. A real fix would repaint the cut each scroll step in screen space (started, dropped).

### 2026-12-15: dot wallpaper in the accent colour (no new image)

tetris-dots reads Denial's `appearance.customAccentColor` from settings.json (checked every 2 s, read
when its mtime changes) and fades the dots and glow over to it; that value is what Accent colour →
From wallpaper writes. Rebuilt on the phone with build.sh, service restarted. Seen at 14:44 with the
home photo switched off for the test: yellow dots and glow, yellow-tinted icon tiles. Home photo
switched back on afterwards.

### 2026-12-15: status bar shade (no new image)

The user: the status bar is hard to read on the corgi photo. New Style (CMF) → Status bar shade
(`tetris_style.status_scrim`, default on): a gradient from black 65 % to clear, top padding + 88 px
tall, behind the status bar while no app is open (status_bar.dart) and on the lock screen
(lock_screen_pane.dart, fades with the ambient state). Seen on home at 14:40: time and battery on a
dark band. First try at 50 % was too faint. Not seen: the lock screen band.
Also seen after unlocking: with Accent colour From wallpaper, Denial's shade tiles and sliders are
in the photo's yellow, and the home icons follow the accent.

### 2026-12-15: accent from the wallpaper, everywhere (no new image)

Double tap to sleep: already in Denial (home background and lock screen, `blankDisplays`). Seen: a
double tap on empty home and on the lock screen turned the panel off (DSI dpms Off). A blanked screen
locks; the screen came back with a KEY_POWER pressed through a temporary uinput device
(scratchpad pwrkey.py), not by a touch. Our vtouch.py reconnects per call (0.6 s), too slow for the
360 ms double-tap window: dtap.py taps twice on one connection.

New Style (CMF) → Accent colour (`tetris_style.accent`: Orange (default) / From wallpaper). From
wallpaper: one colour from the lock photo (`_photoTintProvider`, the hue pick from the icon tint)
drives every Tetris accent (`_accentOf`: clocks, weather city, unread dots, animations, icons;
the lock clock's White choice still wins there) and is written into Denial's custom accent
(`setCustomAccentColor`, so shade, Settings and switches follow); switching back to Orange writes
0xFFFF6A13. Icons (CMF) → Icon colour is now Follow accent / Orange and no longer needs Photo with depth.
Seen with corgi-cc0.jpg on the lock screen: city name and unread dots in pale yellow; settings.json
customAccentColor 0xffffe962. Left on for the user. Not seen: Denial's shade and Settings in the new
colour (phone locked, shade does not open there), the home screen in this mode.

### 2026-12-15: icons take the wallpaper's colour (no new image)

New choice Icons (CMF) → Icon colour (`tetris_icons.tint`: From wallpaper (default) / Orange). With
Photo with depth on, home's icons are drawn through a colour matrix (each channel R·a + B·(1−a), tile
lifted 14 % towards a): white stays white, black tiles turn a dark shade of a, orange becomes a. The
colour is the most common hue among the colourful pixels of the photo shrunk to 24×24, at value 1 and
saturation 0.55 to 0.9. Seen at 14:27 with corgi-cc0.jpg: the green bokeh won, giving yellow-green
accents and dark olive tiles on dock and grid. With the photo off (dot wallpaper) icons stay orange.
Not seen: the 900 ms fade to a new photo's colour; folders' small icons up close.
Also written: docs/WISHES-cmf.md, what owners ask for online and what we can do about it.

### 2026-12-15: depth on the home screen (no new image)

New switch Home clock (CMF) → Photo with depth (`tetris_home.photo`, default off; needs the lock
Depth effect on). Home then draws the lock photo as its backdrop (under home's own 0x14 scrim) and,
over the home clock, the photo again cut by wallpaper-depth's `lock-mask.png`, placed in screen
space so it lines up. Both images are read once from `~/.cache/denial/wallpaper-depth`
(`lock-mask.json` names the photo; it holds a bare path, not a `file:` URI: the first build
assumed `file:` and showed nothing). Seen at 14:21 with corgi-cc0.jpg: the photo behind home, and
the corgi's ear in front of the "CLOUDY GOETTINGEN" weather text. Left on for the user.
Not seen: a photo whose subject reaches the digits; the fade when home hides; a new lock photo
(the mask reloads when wallpaperDepthProvider counts a new one, untested).

### 2026-12-15: analog and word clock faces (no new image)

The "Clock face" choice (Lock (CMF) and Home clock (CMF), was "Time") gained Analog and Words.
Seen on the home screen: Analog at 14:13 (a dim disc of dots 23 across, hour marks with 12 in the
accent, hands as dot lines, an accent second dot gliding round with a short tail; the disc was then
dimmed from 0x24 to 0x12 white so the hands stand out) and Words ("IT IS TEN PAST TWO", then
"IT IS A QUARTER PAST TWO"; letters padded to 5 dots after the first try clipped the right edge).
Under the words one accent dot per minute past the five (not seen: minute 15 has none). Both faces
morph like the digits when the time changes. The home clock was set back to One line afterwards.
Not seen: either face on the lock screen.

### 2026-12-15: quick settings tile animations (no new image)

Built and installed; the shade opens and tiles toggle as before (rotation off and on again). Not seen
by eye: tiles squeeze to 0.94 under the finger and spring back, and 14 accent and white dots spark
from the tap point when a tile turns on (on top of Denial's pour). `quick_settings_tiles.dart` patch in
fork.py; Settings → Style (CMF) → "Quick settings tiles". No shade-edge effect: the shade's parts
scale in (ColorOS reveal), there is no moving edge to follow.

### 2026-12-15: unlock and app launch animations (no new image)

Built and installed, no errors in the shell log; not seen by eye (each lasts under 0.7 s, screenshots
come too late):
- Unlock: `TetrisUnlockSeam` over Denial's slide (`shell_secure_stage.dart`): a shimmering row of accent
  dots with a glow on the edge between the lock screen and home, brightest halfway, sparks below it.
- App launch: home icons squeeze to 0.88 under the finger and spring back (elasticOut,
  `home_app_tile.dart`); a burst of 12 accent and 8 white dots from the icon, drawn above the flying card
  in `app_flight_layer.dart` (a burst at the home tile was hidden under the card).
Settings → Style (CMF): "Unlock seam", "App launch".

### 2026-12-15: notification animations (no new image)

Seen on the phone: with Do Not Disturb briefly off (the user's setting, put back on right after), a
test notification's pop-up had a row of accent dots along its bottom edge, full at 0.9 s and running
out from both ends at 2.7 s. The home clock showed three accent "unread" dots beside the battery
(one per app with unread notifications).
Built, not seen: the pop-up's spring entrance (fade + scale 0.88 to 1, easeOutBack, on top of
Denial's slide), the ripple when a new app's dot lands, the dots' slow breathing, and the face
growing in dot by dot when it first shows. Settings → Style (CMF): "Notification pop-ups",
"Notification dots on the clocks", "Dot animations". Pop-up patches: fork.py
(`notification_banner.dart`, `mobile_notification_banner.dart`).

### 2026-12-15: animated dot weather, digit morph, charging animations (no new image)

Seen on the phone: the weather row is now part of the clock face (home and lock, switch "Weather" on
each page): an 11×11 animated dot icon, the temperature in large dots, the sky and the city (accent) in
small dots. City set to Göttingen at the user's request (`weather.mode: manual`); umlauts are written
AE/OE/UE because a dotted O reads as an 8. The home clock now hangs from the top of its tile
(`top: 0.11`) instead of being centred, with a wider gap before the weather row (user's request).
Built, not seen: the icon animations for other conditions (sun shimmer, rain, snow, storm flash, fog,
stars), the digit morph each minute (screenshots missed it twice), the charging wave across the time
and the battery fill loop. Settings → Style (CMF) → "Dot animations" turns all of them off.

### 2026-12-15: weather and now playing under the home clock; AOD research (no new image)

Seen on the phone: Home clock (CMF) has two new switches, "Weather" and "Now playing" (both on). With
Denial's weather set to manual/Berlin for the test, the home clock showed "10° CLOUDY" in dots under the
clock. Weather was switched back off after the test (`weather.mode: off`, the user's setting): the row
stays hidden until the user turns Denial's weather on. The dot font gained ° - . , ' ! ? / & and the
play/pause marks `>` `=`.
Not seen: the now playing row (no player was running). Tap = play/pause, hold = next, via
`mediaPlayerServiceProvider`. The weather row sits at the bottom of the clock tile, not right under the date.

Always-on display, not built: Denial's AOD (`ambient_display.rs`) needs a panel that keeps its last
frame by itself while the host is off (Denial's rm692h5 driver: `ambient` module parameter, DCS idle
mode in `disable`). Our s6e8fc3x02 runs in DSI **video** mode (`MIPI_DSI_MODE_VIDEO`); stock Android
switches the DSI host to command mode for doze (`panel_doze_get_mode_flags`) before its AOD sequence
(`F0 5A 5A`, `53 20`, `51 03 FF`, ...). Guess: the mainline MediaTek DSI driver needs a runtime
video/command switch first; that is a kernel project of its own.

### 2026-12-15: GPS test in Settings → Tests (CMF) (no new image)

The GNSS stack from 2026-12-13 still runs: `cmf-mnld`, `cmf-gnss`, GeoClue active; NMEA once a second on
`/run/t2-gnss/nmea.sock`; EPO files in `/var/lib/cmf-vendor/data/vendor/gps`. Indoors: no satellites, fix quality 0;
`PMTKAGC` now reads 0 (on 2026-12-13 it was 2707-6989; not understood yet).

New: `devices/tetris/tests/` (`tools/install-tests.sh`). Settings → Tests (CMF) → "GPS test" sets
`tetris_tests.gps`; `cmf-tests.path` (user unit, watches settings.json) runs `cmf-tests.py`, which starts or stops
`cmf-gps-test.service`. `gps-test.py` reads the NMEA and keeps one notification up to date: satellites seen and used,
time to first fix, accuracy, distance moved since the first fix. It stops after an hour (and turns the switch off) or
when switched off, then leaves a summary notification. Full NMEA in `~/.local/state/cmf/gps-test.log` (has the
position: stays on the phone). Seen: switch on → notification "0:37: 0 satellites seen, 0 used. No fix yet."
updating in place; switch off → service stops, "Stopped after 0:15. No fix." Not seen: a fix (needs open sky; the
user will walk with it).

### 2026-12-15: status bar side margin (no new image)

The user: the rounded screen corners crowd the status bar's time and battery. Denial's
`_StatusGeometry.collapsedHorizontalInset` is a constant 20; fork.py makes it follow Settings → Style (CMF) →
"Status bar side margin" (12-60, default 34, the lock screen's own status inset), live. Seen: time and battery
moved from about 40 to 64 physical px from the edges; the open shade is unchanged.

### 2026-12-15: depth effect on the CPU (lavapipe), screen stays smooth (no new image)

`wallpaper-depth` from `[cmf-denial]` (CI run 49532810481, `2026.12.09.r3-1.10`): our binary in
`/usr/lib/wallpaper-depth/` with Mesa's lavapipe (`libvulkan_lvp.so` and an ICD file from Arch Linux ARM's
`vulkan-swrast`, private to it, so no conflict with `mesa-denial`); `/usr/bin/wallpaper-depth` is
`denial-cmf/wallpaper-depth.sh`: only the lavapipe ICD, `PAN_I_WANT_A_BROKEN_VULKAN_DRIVER` unset,
`WALLPAPER_DEPTH_CPU=1` (patch 0002 picks the CPU device), 4 threads, `chrt -i 0 nice -n 19`.

Seen on the phone: `wallpaper-depth mask` on a camera photo finished, rc 0, 142 s ("gpu": "llvmpipe"), mask
written. Load about 3, screenshots during the run showed the clock moving; no freeze. First run failed because the
binary looks for models beside itself; the wrapper sets `WALLPAPER_DEPTH_MODELS`.
Settings → Lock screen (CMF) → "Depth effect" (default on) hides the subject layer when off (patched
`_LockDepthForeground`).

Seen with a test photo (CC0 corgi from Wikimedia Commons, `~/Pictures/Wallpapers/corgi-cc0.jpg`, set as the lock
wallpaper with `useSystemWallpaper` false): Denial started `wallpaper-depth mask` itself; the mask is clean; on the
lock screen the ears and head cover the time's dots, date and status stay in front. Depth effect off/on via the
setting swaps that live. Two upstream checks hid a lock photo behind our live wallpaper (`tetris-dots` is a
wallpaper client): the lock backdrop drew the client over the photo, and `_LockDepthForeground` returned nothing
whenever a client exists. fork.py now applies both only when the lock has no wallpaper of its own.
Dot text got a soft dark halo under lit dots: date and battery were hard to read over white fur.

### 2026-12-15: depth effect: wallpaper-depth finds PanVK, then freezes the screen (no new image)

Patch `denial-cmf/phonewave/0001-...patch`: `InstanceFlags::ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER` in `gpu.rs`
(PanVK reports conformance 0.0.0.0). `denial-cmf/build.sh` rebuilt it on CI (run 49529687126, success) as
`wallpaper-depth 2026.12.09.r3-1.7` in `[cmf-denial]`.

Seen on the phone:
- Without `PAN_I_WANT_A_BROKEN_VULKAN_DRIVER=1`: still "Error: no Vulkan GPU" (PanVK refuses arch v11 then).
- With it, `wallpaper-depth mask` on a camera photo ran on the GPU, and the user reported "Screen froze". Load
  went to 17; the kernel, network and ssh stayed up; `pkill -9 wallpaper-depth` ended it. The screen drew again
  (clock moved on), no panthor faults in the kernel log. No mask was written.
- `deniald`'s environment has `PAN_I_WANT_A_BROKEN_VULKAN_DRIVER=1`, so Denial picking a photo wallpaper would run
  our build the same way. Upstream's package is back on the phone (fails fast), and `build.sh` builds
  wallpaper-depth only with `CMF_DEPTH=1`, so `[cmf-denial]` drops it on the next run.

Guess, not checked: the models' long compute dispatches hold the GPU (one Panthor queue, no preemption between
our compositor and a compute job), so deniald cannot present. Options: run the mask on the CPU (slow, but once per
wallpaper), split the dispatches smaller, or a lower Panthor group priority for the job.

### 2026-12-15: dot styles looked at as a user, fixed (no new image)

User report: some text not dotted, clock too big, dots read as solid, clock squished to the top. Seen and fixed:
- Dots touched at arm's length (radius 0.42 of the pitch, about 1 px gaps): now 0.32.
- Status bar time and battery percentage, shade clock and date were Denial's font: now `TetrisDotText` (5x7
  dots, upper case; falls back to Denial's text for letters the font lacks), Settings → Style → "Dot-matrix
  status text". Seen on the phone.
- Home clock took 92 % of the width: now 60 %, centred in its tile's height. Seen.
- App icon dots blurred together on the 8 px grid: "Bold" grid (11 px cells, radius 3.6) is the default, "Fine"
  keeps the old one (Settings → Style → App icon dots). Thin strokes now count from a fifth of a cell (Steam, Gravity
  Wars lost most dots before). Seen in the drawer and home.
- The launcher caches icon images by path: a remade icon at the same path stayed the old (deleted) one and showed
  as a white square. Dot icons are now named `name@grid-mtime.png`, older ones removed.
- `home.py`: the clock tile spans rows 0-3 (was 0-1, with 2-3 kept empty); applied with a `denial.service` restart
  (user OK). Seen: the clock sits in the middle of the top band. The dock looked Revenge up as `com.discord`, so it
  dropped out; it is `app.revenge` (fixed).

### 2026-12-15: dot-matrix home clock, app icons and status glyphs, each with settings (no new image)

Custom styles on top of Denial, each with a switch back to Denial's own look (`tetris_lock.dart`, `fork.py`,
`devices/tetris/rice/icons.py`).

Seen on the phone:
- Home clock tile drawn by our dot face (`tetrisHomeClockFor`, patched into `home_tiles.dart`): one line
  `12:11`, centred, date with an orange mark, battery `98%` with the orange bolt while charging.
- Status bar Wi-Fi (3 levels) and battery (7 steps) in dots, patched into `shade/status_glyphs.dart`. Empty
  Wi-Fi segments dim, not hidden. Battery fill keeps Denial's fill colour (green while charging).
- App icons in dots: `icons.py dotify()` samples each finished 256 px icon on an 8 px grid over 36..220 and
  draws a dot where a third of the cell is ink, in the ink's mean colour (orange accents survive). 33 icons
  in 7 s, cached in `~/.local/share/tetris-rice/dots/`. Grid, folders and dock show them.

Settings pages (built, opened only through the settings document so far, not tapped through):
- **Style (CMF):** accent (orange, white), dot-matrix icons (`tetris_icons.dots`, default on).
  `tetris-icons.path` now also watches `~/.config/denial/settings.json`, so the switch remakes the icons.
- **Lock screen (CMF):** face, time stacked or one line, position centred or left, unlit dots, size.
- **Home clock (CMF):** face, time one line (default) or stacked, position, unlit dots, size.

Not yet checked: the lock face centred (built with the align option, not screenshotted after the PIN was
entered); mobile signal bars in dots (no SIM data to show); switching each option on the phone.

### 2026-12-15: our own lock screen, a dot-matrix face (no new image)

`devices/tetris/lock/tetris_lock.dart`, copied into `tetris_desktop` by `tools/install-keyboard.sh`; `fork.py` puts it
in place of `HomeClockWidget` in the mobile lock screen's clock block (desktop and tablet keep Denial's) and swaps
the lock glyph. It is drawn in Denial's three layers (time, date, status), so the depth effect still puts the
wallpaper's subject over the time once `wallpaper-depth` works. Face: date and battery in a 5x7 dot font, the time
stacked HH over MM with the unlit dots faintly shown, accent for the date mark, charging bolt and a low battery.
Settings → Plugins → "Lock screen (CMF)": on/off, stacked or one line, accent (orange, red, white), unlit dots,
size 60-100 %. Seen on the phone: it builds (`denial-plugins apply`) and shows as described; the battery fills
every inner row up to the level (user asked for that). Not seen yet: the settings page, the one-line layout, a low
battery. The time is held to the clock block's height (about 234 logical px here).

### 2026-12-15: patch fork of Denial (`[cmf-denial]`); settings saving and the saturation freeze fixed (no new image)

**The fork** (`denial-cmf/`, workflow `.github/workflows/denial-cmf.yml`). `build.sh` reads the version from
packages.denialwm.org (denial 0.7.3-1), checks upstream's package signatures with `denial-repo-key.asc`, clones the
same tag, applies `denial-cmf/patches/` with `git am`, builds deniald (`cargo build --release --locked --features
flutter --bin deniald`, 5 min on `ubuntu-24.04-arm`), and repacks `denial` and `denial-plugin-manager` (it holds the
plugin build kit) under upstream's names with pkgrel `1.RUN` and `provides` of upstream's exact version. Patched kit
files get new sha256 sums in `kit.json`. CI publishes to release `denial-repo` daily (05:17 UTC, skipped when
upstream version and patches are unchanged) and on pushes. Patches are made in `refs/denial` (branch `cmf` from
`v0.7.3`) with `git format-patch v0.7.3..cmf`.
- CI runs 49509903691 (pacman Landlock sandbox fails in the container: `DisableSandbox`), 49510134185 (kit is in
  `denial-plugin-manager`), 49511448942 (pipefail in `ls`), 49512655301 (repo-add's db link), 49514075252: success,
  `denial-0.7.3-1.5` and `denial-plugin-manager-0.7.3-1.5`.
- Phone: `[cmf-denial]` (SigLevel Optional TrustAll; release assets are unsigned) above the `Include` of
  `/etc/pacman.d/denial.conf` in `/etc/pacman.conf` (old file `/root/pacman.conf.before-cmf`). Installed 0.7.3-1.5,
  `tools/install-keyboard.sh` rebuilt `tetris_desktop` from the patched kit ("Your plugins are running"),
  `denial.service` restarted.

**Patches and what was seen on the phone:**
1. Settings saving (reported upstream as denialwm/denial#428, unit test added): the worker accepts the file if it
   holds either its own last write or what deniald last read in. Seen: file edited from outside (opacity 0.9), then a
   `settings.document.apply` (0.7): the file read 0.7, no "skipped background settings write" lines.
2. Saturation freeze: while an output rebuild waits for frames in flight, the repeated rescans no longer ask Flutter
   for another frame (`topology_draining` in `reconfiguration.rs`). Seen: dragging the shade's saturation bar up and
   down 7 times gave 1 rescan and "restarted Flutter with reconfigured native output pools generation=2"; the screen
   stayed live (the shade closes on that restart). Before: about 360 rescans a second and a frozen screen.
3. Home editor switch "New apps on home" (shown when the app drawer is on). Seen: the switch shows, turned off it
   saves `"newAppsToHome": false` in `~/.config/denia-home/layout.json`. Not seen: a newly installed app staying out
   of home. The switch is left off.

**Lock-screen depth (wallpaper subject over the clock).** Denial has it (`_LockDepthForeground`), fed by
`wallpaper-depth mask` (phonewave) for a still `file` wallpaper. Our wallpaper is `tetris-dots.png` (no subject).
On a camera photo: "Error: no Vulkan GPU", with and without `PAN_I_WANT_A_BROKEN_VULKAN_DRIVER=1`; the Vulkan loader
finds `panfrost_icd.json`. Read in phonewave `services/wallpaper/wallpaper-depth/src/gpu.rs` and wgpu-hal
`vulkan/adapter.rs`: wallpaper-depth builds its instance with default flags, and wgpu hides an adapter whose
conformance version is 0 unless `ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER` is set; `WGPU_ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER=1`
made no difference, as expected since the env is not read. Guess, not checked: PanVK on G615 reports conformance 0,
and a one-line patch (`flags: InstanceFlags::from_env_or_default()`) would get the GPU. Whether the models then run on
PanVK is unknown.

**Play Protect** ("device isn't Play Protect certified" in Droidloom): certification is Google's device attestation.
We do not spoof it. The legitimate route is registering the GSF ID at google.com/android/uncertified; apps that need
device integrity may still refuse. This belongs to Droidloom/GApps, not to Denial.

### 2026-12-15: our keyboard back on 0.7.3, taller, with Settings; controller settings; deniald stops saving settings (no new image)

The 0.7.3 update had put the stock desktop back: Denial's plugins must be rebuilt for each new kit, and
`denial-plugins status` said so. `tools/install-keyboard.sh` rebuilt `tetris_desktop` on 0.7.3 (fork.py's patches
all matched). Changes, each seen on the phone:

- **Height.** Stock caps the keys at 338 logical px (`edgePanelKeysMaxHeight`), a quarter of this screen, so the
  old 37 % patch never took effect. fork.py now drops the cap and takes the share from Settings
  (`ReferenceShellMetrics.oskShares`, default 33 % upright, 40 % on its side). Seen: 33 % and 40 % both apply.
- **Settings pages.** Settings → Plugins lists "Keyboard (CMF Phone 1)" (height, height on its side, number row,
  copy and paste, terminal keys) and "Game controller (Steam Play)" (size, opacity, d-pad above the left stick,
  d-pad diagonals). Our desktop publishes them (`core/denial_shell.dart`'s `pages:`).
- **Copy and paste.** With no word typed, the strip shows Select all, Copy and Paste (Ctrl+A/C/V). In kitty it
  shows Copy output and Paste: Ctrl+Shift+V, and Ctrl+Shift+Y, which `kitty-tetris.conf` maps to
  `launch --type=clipboard --stdin-source=@last_cmd_output`. Seen: text copied elsewhere pastes into kitty;
  `echo hi`, Copy output, Paste gives `hi`. kitty takes no touch, so a finger cannot select there (tried).
- **Terminal keys.** With kitty in front, a row of Esc, Tab, Ctrl, Alt, ~ | / - and the arrows sits above the
  number row (the foreground app id comes from `shellControllerProvider`). Seen: Ctrl+L clears, Ctrl+U clears
  the line, Up recalls the last command; no autocorrect in kitty. Other apps do not get the row.
- **Hit areas.** The keys already tiled the whole keyboard, gaps included. New: a letter that continues one of
  the predicted words takes a touch up to a third of a key into a neighbour that does not; drawing is unchanged.
  Seen in Settings' search: after "th", a tap 19 px inside W typed "e" ("The"); a tap 50 px inside W typed "w".
- Also fixed: PgUp/PgDn (deniald knows `PageUp`/`PageDown`, not `Prior`/`Next`); Ctrl or Alt with a manual Shift
  sends the capital (Ctrl+Shift+letter).

The controller (`tetris-pad`) reads its options when it starts: size scales every control, opacity is applied
when the frame is copied, "d-pad above the left stick" swaps the two, diagonals off gives one direction at a time.
Seen: the options read back on the phone from deniald (opacity 0.55 while set); the 4-way d-pad and the parser
pass a self-check. Not seen yet: the controls drawn at another size or opacity in Steam Play.

**deniald stops saving settings** (Denial 0.7.3, upstream bug, observation): after it takes in an edit made to
`settings.json` from outside, every later save logs "skipped background settings write because the file changed
externally" until deniald restarts. Changes still apply live but are gone after a restart. Logged 22 times this
boot, the first on 2026-12-14 16:52. Read in refs/denial (`compositor/src/bin/deniald/settings.rs`, worker loop):
the worker checks the file against `last_disk_bytes`, which changes only at start and after its own writes, and
prefers it over the write's own expected bytes. So tetris-pad asks deniald (`settings.document.get` on
`$XDG_RUNTIME_DIR/denial/control.sock`) and reads the file only when that fails. Not reported upstream yet.

### 2026-12-15: Denial 0.7.3; Steam Play full screen, Gravity Wars played with the pad (no new image)

Denial went from 0.7.1 to 0.7.3 (the user's package update). `tools/build-apps.sh` now builds Settings from
denial-apps `4a9576d` (0.7.3's); `settings-tetris.patch` applies unchanged. Seen: our Settings build starts from
the launcher and shows the credits. The USB network was down once this session: writing `""` and then
`11201000.usb0` to `/sys/kernel/config/usb_gadget/g1/UDC`, then `nmcli con up "Wired connection 1"` on the
computer, brought it back.

The 84 px touch offset in labwc is fixed. Read in refs/denial (v0.7.3): deniald places a phone window 48 logical px
down (`MOBILE_STATUS_INSET`, `insets.rs`) and draws it under a status-bar strip, and the shell maps touches through
that strip. labwc's window (wlroots' Wayland backend) was drawn from the top of the screen without it. Full-screen
windows get neither inset nor strip. wlroots' backend has no call for full screen, so
`devices/tetris/pad/play-fullscreen.c` (a preload) sends `xdg_toplevel.set_fullscreen` when wlroots adds the
toplevel's listener. labwc has `cap_sys_nice`, so glibc ignores `LD_PRELOAD` for it: `tetris-play` starts it
through `ld-linux-aarch64.so.1 --preload`. Seen: labwc's output became 494x1097 (the whole 1080x2398 screen), taps
logged in X land under the finger, and every pad control reaches the uinput gamepad (key and axis events read back).
The pad has its own portrait layout now: the d-pad and right stick sit below the left stick and the face buttons,
clear of the home gesture.

Steam Play is a launcher entry (`tetris-play.desktop`). Closing its card in recents sends labwc's window a close;
the preload then runs `steam -shutdown`, and labwc's autostart ends labwc when Steam exits. Seen: with Gravity Wars
running, swiping the card away ended the game, Steam, the pad and labwc within 5 s. The home gesture leaves the
full-screen window as with any app. `devices/tetris/rice/icons.py` now also themes `/usr/local/share/applications`,
and it points Steam's game shortcuts (`Exec=steam steam://rungameid/N`) at `tetris-play`, with the game's icon
themed.

Gravity Wars (877150) is installed and runs under FEX and Steam Linux Runtime (soldier). Seen, launched from its
drawer icon: Unity's setup dialog (asks every launch; OK starts the game), then the title screen. Seen with the
pad: Start opened the main menu, A joined the lobby, Start began a match, a stick drag lit the stick while the match
ran. Not confirmed: that the ship follows the stick (the screenshot does not show it) and d-pad menu moves. While
it ran: about 6 cores busy in the game, load 9.9, CPU 64 °C.

Debugging note: while labwc runs there are two Wayland sockets; grim must use deniald's (`ss -xlp | grep deniald`),
labwc's hangs.

Left on the phone: Steam Play and Gravity Wars in the launcher; nothing running.

### 2026-12-14: tetris-play, Steam in labwc with the pad; touches land 84 px high (no new image)

labwc 0.20.3 is installed (user's OK). `devices/tetris/pad/tetris-play` runs labwc as a Denial window, with
Steam and `tetris-pad` inside it (labwc's own Xwayland, `:1`). Seen: Steam's UI and the pad's controls over it,
Steam's "Controller Connected: Xbox 360 Controller", and stick axes on the uinput device from a drag.

Not working: inside the labwc window every touch lands 84 px (the status bar, 39 px in labwc's space) above the
finger. Seen with labwc's root menu: a tap at y 104 opened it at y 20. Denial draws the window from the top of
the screen but maps its touches as if it began below the status bar. So the pad's small buttons miss, and so do
taps on Steam's buttons; the stick still catches touches. Not traced in deniald. Also seen: X11 Steam on `:0`
draws below the status bar, so the mismatch may be particular to the wlroots window.

Left on the phone: `tetris-play` and `tetris-pad` in `/usr/local/bin`, nothing starts them. Steam is plain Steam
again (the `/usr/local/bin/steam` redirect is removed). Gravity Wars (877150, native Linux, 315 MB) was picked as
the light test game; not installed, the Install tap missed.

### 2026-12-14: on-screen game controller, not on screen yet (no new image)

The user asked for a controller overlay for Steam games. `devices/tetris/pad/tetris-pad.c` makes a uinput gamepad
("Xbox 360 Controller (tetris-pad)", Xbox 360 USB ids) and draws its controls with cairo; its input shape is only
the controls. `/dev/uinput` goes to the seat user through `rootfs/etc/udev/rules.d/60-tetris-pad.rules`. Seen: the
gamepad appears in `/proc/bus/input/devices` and Droidloom picks it up as a controller.

Not seen: the controls on screen. Denial's phone shell does not draw what an overlay would need. Read in refs/denial:
- third-party layer-shell surfaces: `mobile_system_overlay_layer.dart` draws only Denial's own (`dev.denial.*`)
  overlay, as a dimmed card;
- X11 override-redirect windows: the phone scene does not draw popup surfaces on their own;
- plugin surfaces: only the desktop scene draws them.
Tried: the layer-shell version (configures, commits, buffer released, nothing visible), then the current X11
version (deniald logs `mapped X11 window ... override_redirect=true title="tetris-pad"`, nothing visible over
Steam). Next: run Steam inside a nested compositor window (labwc, about 1 MB with wlroots0.20), where the
overlay is drawn; it needs the user's OK to download.

### 2026-12-14: credits; our Settings build was never started (no new image)

The user asked to be credited as the main developer, with Denial's author for the groundwork. About Denial now
opens Credits with "Main developer on the CMF Phone 1: Tay Maerz", then Doctor Logix under "Denial's groundwork:
conceived and built by" (`devices/tetris/apps/settings-tetris.patch`). The boot tail's `denial/credits` line is
reworded to match for the next image; Settings skips that line, since the block above says it.

Found on the way: the Settings entry (`org.denialwm.Settings.desktop`) runs `/usr/lib/denial-apps/settings`, so
the patched copy in `/usr/local/bin` (since `tetris-0023`) never ran from the launcher. That includes its
Ringtone, Vibrate for calls and Touch sounds rows. `icons.py` now points the entry's Exec and TryExec at
`/usr/local/bin/denial-settings` when it exists. Seen: the launcher starts that copy and the credits show.

### 2026-12-14: Steam (no new image)

Denial's repository has it: `pacman -S denial-steam denial-fex-steam`. `denial-steam` is a launcher
(`/usr/bin/steam`) that installs Valve's linuxarm64 Steam client into `~/.local/share/Steam` on first start
(476 MB) and runs it on Xwayland (`:0`). `denial-fex-steam` is FEX as a compatibility tool for x86 Proton; its
dependency `denial-fex-guestos` fetched FEX's x86 Arch root (2.2 GB, `ArchLinux-2026-08-11.ero`) in 58 s and mounts
it (erofs) at `/usr/share/guestos/fex-mesa`. The kernel has 4 KiB pages, erofs and `ntsync` (module), as both need.

Seen: the client updated itself and shows its sign-in screen, native ARM64 (9 `steamwebhelper` processes).
Not yet: signing in (the user's), a game through FEX and Proton, Steam on the home grid.

### 2026-12-14: Vulkan for Android apps (no new image)

`tools/build-android-panvk.sh` builds PanVK as an Android HAL with NDK 30: the host's Mesa commit (98a55f45, as
mesa-denial), first Mesa's OpenCL C compilers for the PC (as the mesa-denial recipe does; libclc and
spirv-llvm-translator come from Arch's packages, checked against pacman's sync database and unpacked under
`out/`), then the driver against Mesa's Android stubs, libdrm linked in. It needs only Android's LLNDK
libraries (`libhardware`, `liblog`, `libnativewindow`, `libsync`, libc and friends); the script checks that.
Two patches in `devices/tetris/mesa-android/`:
- `panvk-no-switch-on-android.patch`: PanVK refuses arch v11 (this G615) without
  `PAN_I_WANT_A_BROKEN_VULKAN_DRIVER`, and Android apps cannot set environment variables for the HAL.
- `u_gralloc-fallback-linear.patch`: an NDK build has no `libui`, so Mesa reads Android buffers through its
  fallback gralloc, which reports no modifier. Droidloom's minigbm allocates linear buffers from a dma-heap,
  so the fallback says linear.

`tools/install-android-vulkan.sh` binds the result over `/vendor/lib64/hw/vulkan.freedreno.so` (Android loads
that file for `ro.hardware.vulkan=freedreno`; the freedreno driver finds no GPU here) and restarts Droidloom.

Seen on the phone:
- `pm list features`: `android.hardware.vulkan.version=4210688` (1.4) and `android.hardware.vulkan.level`.
- `cmd gpu vkjson`: one device, Mali-G615 MC2, API 1.4.367, 172 extensions, including
  `VK_ANDROID_external_memory_android_hardware_buffer`. logcat: "Using fallback gralloc implementation".
- With `setprop debug.hwui.renderer skiavk`, Calendar runs on "Skia (Vulkan)" (`dumpsys gfxinfo`): right colours
  and layout, month swipes drawn. The property is back to `skiagl`; Android's UI stays on GL.
- A full rebuild with the script takes 90 s on the PC. The 24-hour sampler stayed on boot 8b4371c0, kerr 0.

Guesses: apps that pick Vulkan when it exists (games, some browsers) now run on PanVK, which Mesa calls
non-conformant; a misbehaving app can be pointed back at GL only by removing the override. Buffers that are
not linear (none seen) would draw garbled. Video buffers (YUV) go through the fallback's lock path, untested.

### 2026-12-14: vibration off, GPU levels measured, braun on Vulkan (no new image)

**Vibration.** The user felt Discord's notifications vibrate (about 1 s each), so the motor path works end to end.
Turned off at the user's request: Android `settings put system` `vibrate_on`, `haptic_feedback_enabled`,
`vibrate_when_ringing` and every `*_vibration_intensity` to 0; Denial `vibration`, `keyboardVibration` and
`swipeVibration` false. Seen: a test vibration afterwards is `ignored_for_settings` in `dumpsys vibrator_manager`.

**GPU, measured.**
- Host, EGL surfaceless (`glprobe.py`, scratch): ES 3.2 gives no context; ES 3.1 is the top. Missing for 3.2:
  `GL_OES_geometry_shader`, `GL_OES_tessellation_shader`, `GL_OES_texture_cube_map_array`. Mali has no geometry or
  tessellation hardware, and panfrost does not emulate them: a Mesa feature gap, not a setup error.
- Host Vulkan (`vkprobe.py`): PanVK, Vulkan 1.4, Mali-G615 MC2, only with `PAN_I_WANT_A_BROKEN_VULKAN_DRIVER=1`
  (otherwise no device). deniald sets it; Denial's renderer runs on it every day.
- Android (EGL14 probe in a dex through `app_process`, which needs system_server's environment): ES 3.2 fails
  with `0x3009` (EGL_BAD_MATCH); ES 3.1 gives "OpenGL ES 3.1 Mesa 26.3.0 | Mali-G615 MC2 (Panfrost)". Droidloom
  still declared 3.2 (`ro.opengles.version=196610`) and the extension pack (`android.hardware.opengles.aep`).
- Android has no Vulkan: `ro.hardware.vulkan=freedreno` and the vendor image ships `vulkan.freedreno.so` only.

**Android declares 3.1.** `tools/install-android-gles.sh` puts copies of Droidloom's vendor `build.prop` (196609)
and its feature list (without the extension pack) in `/usr/local/lib/tetris/droidloom-gles` and points
`cell.json` at them. Seen: `ro.opengles.version` 196609, no `opengles.aep` in `pm list features`, Calendar draws.
Guess: Play may now hide apps that require ES 3.2; they would fail on this GPU anyway.

**braun on Vulkan.** The "segfault importing CAMSV buffers into Vulkan" from 2026-12-13 does not happen now. braun's
unit lacked the PanVK switch, so it saw no GPU; with it braun logs "preview on Mali-G615 MC2 (vulkan dmabuf)".
Seen: preview and 16-frame photos on the Vulkan path, same picture as the CPU path; 60 preview frames cost braun
1.42 s of CPU instead of 3.23 s; the Camera app's live preview works. `braun.service.d/cpu.conf` (`BRAUN_CPU=1`)
is replaced by `gpu.conf`. Not known: what fixed the earlier crash (Mesa or kernel updates since are a guess).

### 2026-12-14: our own font and keyboard, Calendar and DAVx5 (no new image)

**Font: Maerz.** `devices/tetris/font/make-font.py` draws the typefaces in code with fontTools: Maerz in Light,
Regular, Medium, SemiBold and Bold, Maerz Mono in Regular and Bold. ASCII, German and Western European letters,
punctuation, €, « », the arrows ← ↑ → ↓. OFL. `tools/install-rice.sh` builds them on the PC; `rice.sh` puts them in
`~/.local/share/fonts/maerz` and sets Denial's `appearance.fontFamily` to `Maerz`, GTK to `Maerz 11` and `Maerz Mono 11`,
kitty to Maerz Mono.

- Seen: `fc-match` finds all seven files. After a Denial restart the shell (clock, home labels, status bar) and kitty
  draw in Maerz.
- deniald loads fonts only when it starts: a plugin swap alone kept the old face (seen). After the first install,
  `systemctl restart denial.service` once.

**Keyboard.** `devices/tetris/keyboard/tetris_keyboard.dart` replaces Denial's on-screen keyboard panel. The user's
complaints: no German layout, slow, looks and key size. It goes in through Denial's plugin manager:

- `tools/install-keyboard.sh` copies `denial_desktop` from the manager's kit snapshot. `fork.py` turns it into
  `tetris_desktop`: our panel in `ShellOskHost`, an opaque sheet without the backdrop blur, keys at 37 % of the
  portrait height instead of 30 %. fork.py stops when one of its patches does not match exactly once.
- `denial-plugins apply` builds it on the phone (about 3 minutes) and swaps it in. A compile error leaves the running
  desktop. Back to stock: `denial-plugins undo`.
- The fork's path dependencies must name the manager's kit snapshot (`~/.local/state/denial/plugins/build-kits/*/runtime`);
  `/usr/lib/denial/plugin-build-kit` gives "Package denial_clock_ui has conflicting local sources".

Layout: a number row, QWERTZ with ü ö ä, shift (a double tap locks), ?123 for symbols, a third page with Esc, Tab,
Ctrl, Alt, arrows, Home, End, PgUp, PgDn, Del and typographic marks, and a number pad for numeric fields. A long press
gives accents (ß on s, é on e). Backspace and arrows repeat. Sliding on the space bar moves the cursor. Suggestions
come from Denial's dictionaries in German and English (`osk.predictionLanguages`), with no autocorrect on space. One
painter draws all keys, so a touch repaints that canvas and rebuilds no widgets.

- Seen in kitty: `echo Grüße` typed (shift, ü, ß from a long press) and run with Enter. Ctrl then c stopped `cat`
  (`^C`). The space bar shows an armed Ctrl in orange.
- Seen in Fossify Calendar's search: the sheet opened by itself with a capital at the start and Enter labelled "Done".
  `Geburtstg` offered `Geburtstag` in orange, and a tap replaced the word.
- Not measured: typing latency against the stock panel. Not built: swipe typing, a layout switch, per-key accessibility.
- Denial opens the sheet by itself for Droidloom apps only when they were started from the home grid
  (`registerLegacyTextInputAppIds` in `home_launch.dart`). For an app started with `am start`, or one started before a
  plugin swap, open the keyboard with the pill. This is stock behaviour, seen twice while testing.

**Wallpaper under apps.** The live dots pause under an app: `tetris-dots` used 0 CPU ticks while Firefox was in front
and 47 to 49 on home (`appearance.pauseLiveWallpaperUnderApps`).

**Calendar and DAVx5** from F-Droid: Fossify Calendar is on the home grid, DAVx5 in the System folder. The user sets up
the DAVx5 account.

### 2026-12-14: Paste in Android apps, Firefox for Android, home screen (no new image)

**Selection toolbar (Cut/Copy/Paste).** Cause in the clipboard note under "CPU thermal" below: Android 17 draws the
toolbar through a SystemUI service that Droidloom's SystemUI does not have. Fix on our side: our own render service,
`de.taymaerz.selectiontoolbar` (`devices/tetris/apps/selection-toolbar/`, built on the PC with the SDK's build-tools 36
and the android-37.1 jar; installed by `tools/install-selection-toolbar.sh`).

- The framework picks the service from `config_systemUiSelectionToolbarRenderService`, read once when
  `SelectionToolbarManagerService` starts. An overlay made with `cmd overlay fabricate` worked until the next Droidloom
  start, then was gone: OverlayManagerService deletes shell-made overlays at boot.
- Static overlay instead (`TetrisSelectionToolbarOverlay.apk`, `isStatic`), bound into Android by an
  `android_file_overrides` entry in `/etc/droidloom/cell.json` over `/product/overlay/DisplayCutoutEmulationWaterfall`.
  The target must exist below `/system`, `/system_ext`, `/product` or `/vendor`; a first try with `/oem` stopped
  Droidloom from starting (restored from `/root/cell.json.before-toolbar`; the installer now rolls back on its own).
  Cost: the "Waterfall cutout" choice in Android's developer options is gone.
- The base class is hidden API (`NoSuchMethodError` on `<init>`, `api=blocked`). The global setting
  `hidden_api_blacklist_exemptions` lets apps use `Landroid/service/selectiontoolbar/` and
  `Landroid/view/selectiontoolbar/` only (it was empty).
- The service draws the toolbar in a `SurfaceControlViewHost` (dark pill, Paste in orange) above the selection, else
  below. Paste calls `onPasteAction(uid)` first, so the clipboard read counts as the user's.
- Seen: long-press in Android Settings' search shows Cut, Copy, Share; with text on the clipboard, Paste too, and a tap
  pasted. Still there after a Droidloom restart. The test left test text on the clipboard.
- Guess: a Droidloom update or setup that writes `cell.json` again drops the override; then run the installer again.

**Firefox for Android** (from Aurora) replaces desktop Firefox, which loads the CPU too much ("The CPU HATES the Desktop
browser", user). `icons.py` hides desktop Firefox; Android Firefox gets the drawn globe. Web links: a hidden
`tetris-links.desktop` is the `http`/`https` handler in `~/.config/mimeapps.list` and runs `open-link.py`, which
starts Firefox with `droidloomctl launch` and then sends the link as a VIEW intent through Droidloom's adb server
(`droidloomctl launch` refuses web links: "not an app link"). Seen: `gio open "https://example.org/?a=1&b=2"` opened
that page in Firefox for Android, query intact.

**Home screen.** `devices/tetris/rice/home.py` writes `~/.config/denia-home/layout.json` while `denial.service` is
stopped (Denial reads it only at startup). One page: clock; folders Chats (WhatsApp, Telegram, Signal, Messages,
Calls), Media (YouTube, YT Music, Amberol), Money (Banking, photoTAN, DKB, bunq), Stores (Aurora, Play Store, Morphe);
Firefox, Files, Bitwarden, folder System (Settings, Sensors, Android settings, Android files, MicroG RE); dock TikTok,
Camera, kitty, Discord (the user's pick). The landscape layout is dropped (it still listed the hidden tools); Denial
reflows the portrait one. Seen on screen. Each Denial start, Droidloom writes its entries again and the stock icons
show for about 4 s until `tetris-icons.path` themes them again.

### 2026-12-14: black and orange look, live wallpaper (no new image)

The user picked the dark look of two tried on the phone ("i like the dark", "I want everything to be Black and
Orange"). All of it is user-level config on the phone, put there by `tools/install-rice.sh` from
`devices/tetris/rice/`; `sh /root/rice.sh off` restores the earlier state, and the earlier Denial settings are in
`/root/settings.json.pre-rice`.

- Denial: accent `#FF6A1A`, dark, lock clock `mono`, `pauseLiveWallpaperUnderApps` on. deniald reloads
  `settings.json` when it changes on disk, so nothing restarts.
- Still wallpaper `~/Pictures/Wallpapers/tetris-dots.png` (drawn by `make.py`), set through
  `~/.local/state/denial/wallpaper` (`file:PATH`, which Denial watches). It is the lock screen's wallpaper and the live
  one's fallback.
- Icons: 28 drawn by `make.py` (dark tile, white line glyph, one orange detail): system apps by Icon name, Android
  apps by package (Morphe's renamed YouTube packages are aliases). The launcher caches icons by path, so a file over
  the old icon name did not show; a copy of each desktop entry in `~/.local/share/applications` with an absolute
  `Icon=` path did, at once. Droidloom rewrites all its entries on every Android install (seen: the first installs
  put the stock icons and names back), so `icons.py` runs from a user path unit, `tetris-icons.path`, watching
  `~/.local/share/applications` and `/usr/share/applications`; it writes only on change, so its own writes end the
  loop. Seen: an entry set back to the stock icon had ours again within 6 s. An app with no drawn icon gets its own
  icon turned into a light glyph on the tile (the pixels unlike its main colour, less what touches its edge; 0.05 s
  an icon, stdlib Python): 15 of the 16 Android icons came out clean in a test, bunq's stripes did not (it has a
  drawn one). Android's Settings and Files are renamed "Android settings" and "Android files". CMake, qv4l2 and
  qvidcap are hidden (`NoDisplay=true`).
- Apps added from Aurora (user's list): Telegram, Signal, WhatsApp, TikTok, Commerzbank Banking, Commerzbank
  photoTAN, DKB, bunq, all installed; not opened by us. Morphe Manager and Morphe's YouTube installed by the user from
  morphe.software.
- GTK: `color-scheme prefer-dark`, `accent-color orange`. kitty: `tetris-rice.conf`, included after Denial's managed
  block. Android: dark already; `theme_customization_overlay_packages` set to an orange palette (whether Droidloom's
  SystemUI applies it is not checked).
- Live wallpaper: `tetris-dots`, our own wlr-layer-shell background client (GLES2, about 300 lines of C, built on the
  phone by `build.sh`). Denial shows any background-layer client as a live wallpaper. A dot grid with two drifting
  orange glows, a pulse ring every 6 s, dots that flare. It draws only on frame callbacks, at most 30 fps, and uses
  fractional-scale-v1 and viewporter for a 1080x2398 buffer at scale 1.75. User service `tetris-dots.service`
  (`graphical-session.target`). The first version moved too slowly to see ("Ion rly see a animation", user); the
  pulse ring and sparks came after.
- Cost on the home screen, cable in, 10 s samples: live: `tetris-dots` 4.7 % of a core, deniald 4.8 %, all CPUs
  4 % busy, GPU 535 MHz on average; still: deniald 0.1 %, CPUs 2 %, GPU 265 MHz (its floor). Under an open app
  (kitty): `tetris-dots` 0 ticks in 10 s. Battery current not measured (cable in).
- Not changed: the status bar's battery colour while on a charger (cyan, a constant in Denial's theme tokens); the
  font.
- Rearranging the grid: Denial reads `~/.config/denia-home/layout.json` only at startup, so the gaps left by the
  hidden apps were closed by long-press drags through `cmf-vnc`. One drag opened the page editor instead; Done
  closed it with nothing lost.

### 2026-12-14: system sleep (`tetris-0046` to `tetris-0053`)

Before: `mem_sleep` offers only `[s2idle]`, `suspend_stats` counted 0 successes. What stood in the way, in order:
- **logind.** phonewave's `/usr/lib/systemd/sleep.conf.d/70-phone-no-sleep.conf` turns suspend off on every phone
  "until their kernels resume reliably"; `CanSuspend` answered `no`. `devices/tetris/rootfs/etc/systemd/sleep.conf.d/80-tetris-suspend.conf`
  allows suspend again; hibernation stays off.
- **The display power domain** refused system sleep (-EOPNOTSUPP) unless `mtk_pm_domains.disp_system_sleep=1`,
  cmf-mainline's own switch. On the command line from `0046`.
- **USB.** mtu3 refuses (-EBUSY, `ssusb_gadget_suspend`) while a USB host is connected. Tests unbind the gadget and
  use SSH over Wi-Fi.
- **No wake source but Power.** The MT6685 RTC driver had no alarm. Kernel patch `0032` adds alarm, interrupt and
  wakeup; DT patch `0010` gives `rtc@580` the PMIF's RCS interrupt for slave 9. Registers from Nothing's
  `rtc-mt6685.c`. The PMIC's RTC interrupt enable is INT_CON0 0x528 bit 0. Seen: a write to its `_SET` register
  0x52a left 0x528 at 0; a direct write to 0x528 made the alarm interrupt fire. The driver read-modify-writes 0x528
  (`0048`).
- **The freezer.** The fingerprint HAL refused to freeze for 20 s, in Kinibi's `iwp_cmd`
  (`wait_for_completion_killable`) while the Goodix TA waited for a finger. Denial locks the session before sleep,
  and the lock screen starts a verify. cmf-mainline patch `0011` makes that wait `TASK_KILLABLE | TASK_FREEZABLE`
  (`0049`); the HAL then freezes in place and goes on waiting after the wake.
- **Charging.** The driver's JEITA limits follow the temperature only while it polls, and nothing wakes the system
  to poll. Kernel patch `0033` refuses system sleep (-EBUSY) while VBUS is present; `sleep_on_charger=Y` (module
  parameter) lifts it for tests.

Denial's settings on the phone (`~tay/.config/denial/settings.json`, the previous file in
`/root/settings.json.pre-phase3`). Denial has no system-wide defaults, so a new install sets these in Settings:
- `suspendMode` `s2idle` (was `deep`, which this kernel lacks).
- On battery: idle screen-off on (30 s, the existing value), idle suspend on after 60 s. Plugged in: unchanged
  (no idle screen-off, no suspend), so the phone stays awake on the charger and the kernel refusal above is a
  safety net only.

Seen:
- `0046`: `rtcwake -m freeze -s 20` (0x528 set by hand): success, `pm_wakeup_irq` 147 (`spmi-rcs`), Wi-Fi back.
- `0048`: 0x528 = 01 after boot; an alarm while awake fires `rtc@580` (3 interrupts) and clears `wakealarm`;
  `rtcwake` with the charger in fails with `cmf-battery: charger connected, no system sleep`.
- `0049`, `systemctl suspend` with a 30 s alarm: Denial powers the display off and releases its delay lock,
  NetworkManager sleeps, freezing takes 8 ms, irq 147 wakes it, Denial restores the display. Again with
  `fprintd-verify` waiting for a finger: freezing 5 ms, success.
- Power wakes it: at 13:29:45 the user's press ended an `rtcwake` sleep (logind: `Power key pressed short`, key
  interrupts 175/176). `rtcwake` had bypassed Denial, so Denial took that press as display off; a second press lit
  it. On Denial's own path Denial knows the display is off.

Charger events (kernel patch `0034`, DT patch `0012`):
- The battery driver found its chip from an initcall that retried for 60 s. Stock's DT has `mt6375@34` on I2C 5,
  interrupt EINT 15 level low, `wakeup-source`. Our DT has that node now and the driver binds to it.
- Power ready and detach are unmasked (stock's `mt6375.c`: events at 0x1d0, write 1 to clear; masks at 0x1f0).
  Either one polls at once and wakes the system, so a charger plugged in asleep gets the limits.
- `0050` did not probe: for a `wakeup-source` node the I2C core already makes the interrupt the wake IRQ (`wake irq
  already initialized`, -EEXIST). That boot had no battery driver. Fixed in `0051`.
- Seen on `0051`: bound, `mt-eint 15 Level cmf-charger`, wakeup enabled, 100 %, 28.5 C. The high-impedance switch
  raises neither event. Not seen: a real plug or unplug.

Drain, measured with the charger high-impedance (0x120 bit 3) so the phone runs from its battery with the cable in
and the gauge's coulomb counter sees it (`/root/drain.sh` on the phone):

| State | Time | Average | Notes |
|---|---|---|---|
| awake, screen on (brightness 1924), Denial idle | 303 s | 134 mA | |
| `rtcwake -m freeze` | 252 s | 69 mA | ended by a Power press; about 60 mA without the seconds awake |
| logind suspend, as Denial does it | 304 s | 79 mA | display off first; about 70 mA without the seconds awake |

So sleep halves the drain and no more: about three days from full (5000 mAh). Guess: the SoC stays in its normal
power state. cpuidle has only WFI and `cpuoff-l`, there is no SPM system suspend (stock's `mtk-lpm`), and the command
line keeps unused clocks, power domains and regulators on (`clk_ignore_unused pd_ignore_unused
regulator_ignore_unused`).

Mistake, for the next agent: restarting `systemd-logind` to load the drop-in cost Denial its DRM master. Its next
commit failed (`Permission denied`), the display power-off before the suspend aborted, and the panel showed the
kernel console (user's photo). A reboot fixed it. logind settings take effect at the next boot.

Not seen yet: Bluetooth and modem wakes, a night on battery. Each resume logs `pin_config_group_set op failed for group
78` four times: the microSD pins' `bias-pull-up = <0x65>`, also at boot; not a sleep problem.

On battery (`tetris-0052`, `tetris-0053`):
- With the cable pulled, the USB controller refused every suspend (`mtu3 11201000.usb0 ... returns -16`, 10 of 10 on
  `0051`). Traced: the port has no VBUS sense. A pulled cable raises one bus SUSPEND interrupt and nothing else: no
  disconnect, no speed change, and of the controller's registers only `USB20_OPSTATE` changes (0x12 to 0x13). mtu3
  clears its `connected` flag only on a speed change. Kernel patch `0035` allows sleep while the bus is suspended;
  with VBUS there the battery driver still refuses sleep.
- Seen on `0053` (user, cable out): Denial suspends 60 s after the screen goes off; Power wakes it, no reset; plugging
  the cable in wakes it.
- Seen on `0052`: one sleep ended 20 ms in, woken by `wlan0` (IRQ 188). Ten 20 s `rtcwake` sleeps with Wi-Fi
  connected all ran to the RTC, and an SSH attempt over Wi-Fi did not wake the sleeping phone. Cause of the one wake
  unknown.
- On `0053` the three sleeps ended after 14-16 s through IRQ 147 (PMIC), with no Power press logged. Android under
  Droidloom (`system_server`) holds a `CLOCK_BOOTTIME_ALARM` timer, and the kernel's alarm timer hands the nearest one
  to the RTC at suspend. Checked (three suspends, cable in, our own alarm at 300 s): with Android's alarm 134 s ahead
  the phone woke at 134.2 s; with it 439 s and 3649 s ahead it slept to our 300 s. So Android's wake alarms wake the
  phone. Denial turns the display back on after every wake, so each one costs a minute awake.
- `echo 1 > /sys/power/pm_debug_messages` logs the IRQ behind each wake (`PM: Triggering wakeup from IRQ`).

Power-off (kernel patch `0036`, in `tetris-0053`):
- The user: shutting down did not seem to turn the phone off. Stock's RTC driver clears PWREN in BBPU at shutdown
  (`mt6323-poweroff` powers those PMICs off the same way); ours did not. `0036` clears it at power-off, not at reboot.
- Seen on `0053` (user, cable out): after a shutdown from Denial the phone stayed off until the user pressed Power
  (journal ends 14:23:12, next boot 14:24:00). Not tested with a charger connected, where MediaTek starts power-off
  charging.
- That shutdown took 1 min 47 s (14:21:25 to 14:23:12): `session-5.scope`, the root autologin on `ttyGS0`, hit the
  90 s stop timeout (the user had seen it on screen). Reproduced with the cable in: `systemctl stop session-5.scope`
  took 90 s, then 16 s more after SIGKILL. Guess: nothing on the host reads `/dev/ttyACM0`, the gadget's write buffer
  fills, the shell blocks writing, and `u_serial` waits up to 15 s at close for the host to drain it. The console was
  bring-up only and gave root to anyone with a cable; `tetris-0054` drops it.
- Seen on `0054`: no session but Denial's; `systemctl reboot` from "Stopping Session 1" to "Journal stopped" took
  2.5 s, and the phone came back 18 s later. That shutdown also logged "Timed out opening hwrng /dev/hw_random" from
  some unit (not looked at).
- Phase 4 started: a sampler (`/root/stab.sh`, transient timer `tetris-stab`, every 5 min while awake) appends Wi-Fi,
  Bluetooth, Denial, battery, sleep counts and kernel errors to `/var/log/tetris-stab.log`. Start 14:52.

### 2026-12-14: battery temperature, JEITA, phase 1 fixes (`tetris-0045`)

Battery temperature (kernel patch `0030`):
- The NTC is on the MT6375's own AUXADC, which Nothing's gauge node names `bat_temp` (channel BATON). The MT6375
  answers on six I2C addresses; `reg >> 8` picks one (MediaTek's `mt6375.c`): 0 TCPC 0x4e, 1 PMU 0x34, 2 BM 0x1a,
  3 HK1 0x4a, 4 HK2 0x64, 5 TM 0x3f. The AUXADC is 0x4xx, so 0x64. From MediaTek's `mt6375-auxadc.c`: write 0x438
  (BATON bit 3, VREF bit 4), wait 1 ms, poll bit 7 of the high byte, read 12 bits at 0x408 (BATON) or 0x40a (VREF),
  2760 mV full scale.
- Seen by hand first: BATON 0x2bd (472 mV), VREF 0xaaa (1840 mV, as the DT's `rbat-pull-up-volt`). With the 24 kOhm
  pull-up and MediaTek's 10 kOhm table that is 8.3 kOhm, 30 C.
- The current compensation: with the charger in high-impedance mode (11 s, phone on battery at -335 mA) BATON moved
  1-2 LSB, about 1 mV. That fits stock's formula (0.007 mV per mA, 10 mV at 1.5 A), not a 70 mOhm drop (23 mV).
  The driver applies stock's formula.
- On `tetris-0045`: `temp` 300, `health` Good. Under two minutes of load on all cores it rose 30.3 -> 33.3 C, and
  33.6 C a minute later.

Charger limits and JEITA (same patch):
- The driver sets what `cmf-charger.timer` set (4.48 V, 1.5 A charge, 1.5 A input) on every 5 s poll, and stock's
  software JEITA from Android's `mediatek,charger` node:
  - no charging below 0 C (until 6 C) or from 60 C (until below 57 C);
  - 4.10 V from 45 C (until below 42 C);
  - stock's 4.48 V at 0-10 C is the normal voltage here.
- Charge enable is PMU 0x120 bit 0 (`mt6375-charger.c`).
- Seen: CV set back to LK's 4.35 V by hand returned to 4.48 V within 6 s.
- The state machine and the table lookup were checked on the host with the driver's own functions (cold and hot
  edges, hysteresis both ways).
- Not seen: a real transition; the battery was not taken past 45 C or below 0 C.
- `cmf-charger` (script, service, timer) is removed from the repo and the phone. `i2c-tools` is no longer needed for
  charging.

USB PHY warning (kernel patch `0031`):
- `failed to initialize role switching` (no graph to the controller, no `usb_role` class) returned before
  `INIT_DELAYED_WORK`. `power_on` then queued the uninitialised work: the `__queue_delayed_work` WARNING on every
  boot.
- The work is now set up first, and is not queued when setup failed. Running it would have set the PHY role to none,
  since there is no role switch. The forced VBUS and ID bits that the gadget runs with are unchanged.
- Seen on `tetris-0045`: no WARNING, and USB networking up.

`slot-success.service` (masked in `devices/tetris/rootfs`):
- It reads slot state only from Qualcomm's GPT (qbootctl) or Tensor's devinfo. MediaTek keeps it in `misc` at 0x800
  (AOSP `bootloader_control`, magic BCAB). Read only, it shows:
  - suffix `_a`;
  - slot a: priority 15, 7 tries, successful;
  - slot b: priority 14, successful.
- So LK does not count down slot a and there is nothing to mark. Teaching slot-success that record is phonewave's
  call (not asked).

GeoClue's demo agent:
- It failed at login: `libnotify.so.4` is missing.
- Denial's `denial-portal` is GeoClue's agent (`/etc/geoclue/conf.d/90-denial.conf`), so the demo agent is now masked
  for the user session.

braun from the build:
- `tools/build-apps.sh` builds braun from phonewave at the pinned commit (`services/camera/braun`) with patches
  0001-0003 and installs it to `/usr/local/bin`. A drop-in points `braun.service` there.
- The packaged `/usr/bin/braun{,ctl}` are back. `pacman -Qkk` reports only their modification times.
- The patched tree equals the hand-patched `out/braun`, except for an AWB debug log that never was a patch.
- Seen: a rear photo through `/usr/local/bin/braun`, 1152x2048, the controller sharp.

### 2026-12-14: Bluetooth earbuds (`tetris-0038`)

Seen on the phone: the user's Nothing Ear (3a), already paired, connects with A2DP and AAC (PipeWire's bluez5
plugin, SBC-XQ and aptX also offered). A quiet 440 Hz tone played straight to the bluez sink: the user heard it.
The speaker stayed the default output: it ranks 1500 against 1010 for Bluetooth, and WirePlumber's state had it as
the configured default. `wireplumber.conf.d/60-tetris-bluetooth.conf` raises Bluetooth outputs to 2000; with the
configured default removed, the buds became the default on reconnect. Two tones played after that: the default
(the buds) and the speaker, both heard by the user.

Calls on the buds (`tetris-0039`): bluetoothd could not offer HFP, `socket(STREAM, RFCOMM): Protocol not supported`;
the kernel had `# CONFIG_BT_RFCOMM is not set`. `tools/build-kernel.sh` now sets `BT_RFCOMM` (and `BT_BNEP` for
tethering). On `tetris-0039` the adapter offers Handsfree Audio Gateway and the buds' card has
`headset-head-unit` (mSBC) and `-cvsd`. Recording 3 s from `bluez_input` in that profile gave only zeros
(64000 bytes, rms 0, peak 0); the kernel logged `hci0: ACL packet for unknown connection handle`. Guess, not
checked: MediaTek's connsys Bluetooth carries SCO voice over PCM to the audio DSP, as Android's audio HAL routes it,
not over HCI; then call audio on the buds needs that path in our audio setup. Switching back to A2DP returns the
buds as the default output.

A Discord call through Droidloom works with the buds (user, "sound seems to work"): the buds stay on A2DP for its
sound, and its microphone is `voice.source`, the phone's own echo-cancelled mic, not the buds'. So VoIP works with
the phone near the speaker's mouth; the buds' microphone still needs HFP voice.

### 2026-12-14: the earbuds' microphone (HFP over BTCVSD, `tetris-0040`, `tetris-0041`)

Seen: stock's DT has `btcvsd_snd: mtk-btcvsd-snd@18830000` (connsys PKV registers, SRAM bank 2, SPI 130,
`infra_ao` + offsets `0xf00 0x800 0x140 0x144 0x148`). Connsys puts the SCO air packets there, not on HCI, which is
why the SCO socket gave only zeros. Mainline has the driver (`SND_SOC_MTK_BTCVSD`) but no board uses it.

- `cmf-mainline/0009-dts-bt-cvsd.patch`: the node at `/`, and `mediatek,bt-cvsd` in the sound node.
- `kernel/0028`: `mt6878-cmf` gets a `BTCVSD` front end (dummy CPU/codec, btcvsd as platform), last in the list,
  dropped when the DT has no `mediatek,bt-cvsd`. It is PCM 6 (`hw:0,6`).
- `tetris-0040`: the driver failed `request_irq` (-EINVAL: it asks `IRQF_TRIGGER_LOW`, the GIC SPI is level-high),
  and the card waited for it: **no sound card at all**. Flashed `tetris-0039` back. `kernel/0029` takes the trigger
  from the DT; `tetris-0041` has the card with PCM 6.
- The PCM carries air data, not audio. Capture: 32-byte packets, 30 bytes of data and a 16-bit valid flag; in WB
  band (`BTCVSD Band` = WB) the data is a clean mSBC stream (60-byte frames, H2 headers cycling, all flagged valid).
  Playback: 60-byte packets, one mSBC frame each. The driver's copy waits for the BT interrupt, which comes only once
  the stream runs: with alsa-lib's default start threshold (the whole buffer, larger than the 18-packet TX ring)
  both directions hang; start threshold 1 fixes it.
- `devices/tetris/bluetooth/cmf-btsco/`: user service, libsbc mSBC decode/encode between PCM 6 and two PipeWire
  nodes (`cmf-btsco.sink`, `cmf-btsco.source`, 16 kHz mono, priority 1). Built on the phone in `/var/tmp/btsco`,
  installed to `/usr/lib/cmf/cmf-btsco`, enabled globally (`pipewire.service.wants`).
- WirePlumber: `bluez5.hw-offload-sco = true`. Its `create-offload-node.lua` (0.5.21) makes loopbacks named like the
  buds' nodes; our copy in `/usr/local/share/wireplumber/scripts/` (WirePlumber looks for scripts in data dirs, not
  `/etc`) targets their far sides at cmf-btsco, and fixes the hook that sets `bluetoothOffloadActive`: upstream
  matches `*.bluez_*put*`, which no loopback name fits, so the SCO link never came up; ours matches
  `factory.name` `api.bluez5.sco.*` and keeps the link while either loopback runs.
- PCM 6 is hidden from PipeWire's ALSA nodes (`node.disabled`); its capture node had ranked 2500, above the phone mic.
  Bluetooth inputs rank 3500 (phone `voice.source` 3000).

Seen after that, with the buds connected in A2DP: a plain `parec` on the default source switched the card to
`headset-head-unit` (mSBC), cmf-btsco logged the first frame, and 12 s gave 119289 non-zero samples of 160000 (peak
1935, quiet room); the card went back to A2DP afterwards. The first ~2 s after the link comes up are digital silence
from the buds. A 500 Hz tone to `bluez_output` in HFP played without errors; not yet heard by the user.

First Discord call (Droidloom) on this: the user said the mic did not work. Seen during it: Droidloom's capture
stream linked to the buds (autoswitch to `headset-head-unit`, cmf-btsco receiving frames), but only about a third of
the bridge's output samples were non-zero. The bridge handed PipeWire whatever it had; the PCM delivers in bursts of
~56 ms, so between bursts PipeWire got zeros. Now it waits for 83 ms of audio before giving any, and again after
running dry: over 15 s, 240156 samples handed out against 240000 decoded, 1990 of them zero-filled at the start.
About half the decoded frames are digital silence from the buds themselves (between words; guess: their noise gate).
Second call: "They hear me" (user). Call audio from Discord into the buds in HFP was not reported as a problem.

### 2026-12-14: camera colour order and autofocus (`tetris-0042`)

The user's rear photo of their monitor next to a reference: blue came out orange, the monitor's blue LED red, and
the picture was blurred. A braun preview on `tetris-0041` showed the same. So `tetris-0019`'s change to BGGR was
wrong: its grey ratios were misread, and the "red LED is red" check then was likely this same blue LED. Both
sensors are RGGB again.

Focus: nothing drove the lens. During streaming, bus 8 answers at 0x0c (focus motor) and 0x50 (EEPROM) besides
the sensor at 0x1a; register 7 reads 0x60, as Nothing's `dw9800w.c` sets it. With that driver's init and positions
written by hand, sharpness at ~50 cm (variance of edges): 0: 135, 200: 132, 400: 254, 600: 198, 800: 124, 1023: 126.
`cmf_cam.c` now has a lens subdev (`dw9800w 8-000c`, `FOCUS_ABSOLUTE` 0..1023, ancillary link to the IMX882) set
up at stream on; braun finds it ("lens dw9800w 8-000c: sweeps 0..=1023") and runs its contrast sweep.

Seen on `tetris-0042`: a braun shot of the monitor is sharp, its blue LED and blue lines are blue. Not checked: the
front camera's colour (same order change), focus at other distances, and the EEPROM's AF calibration (unused).
Exposure: the screen is exposed right and the rest of the room is dark; not changed.

User: "Colors are okay, focus is meh." Raw sweep with `v4l2-ctl` (braun stopped, exposure 7200, gain 4x), the user's
controller at ~40 cm: sharpness (green, 2x2 binned, gradient over mean squared) flat at ~1.0-1.2 from 0 to 352, then
1.98, 2.41, **3.47 at 448**, 2.06, 1.60, back to ~1.0 by 608 and below 1.0 towards 1023. So the in-focus band is
about 100 positions wide, and braun's sweep missed it: it stepped 80, scored the tone-mapped preview (in this light
mostly noise), swept while auto exposure was still changing, never again unless tapped, and `braunctl shot` fired
before the sweep ended.

braun patch `devices/tetris/camera/braun/0002-raw-scored-autofocus.patch` (new `src/focus.rs`):
- the score is taken on the raw frame (MTK layout only; others keep the preview score), at the focus point mapped
  back through rotation, mirror and zoom;
- coarse steps of 64 with an early stop once past a clear peak, fine steps of 16 over +-64, a parabola through the
  best three; a measurement waits (at most 9 frames) for an exposure change to land;
- afterwards it watches: once sharpness or brightness leaves its focused value for 3 frames and then holds still
  for 5, it sweeps again;
- a photo asked for during a sweep waits for it, at most 3 s.
Unit tests in `focus.rs` (a sweep over the measured curve lands within 4 of the peak in under 60 frames). Built
in `out/braun` (cross, as in `tools/build-apps.sh`) and installed by hand over `/usr/bin/braun{,ctl}` (the previous
ones kept as `.prev`). Seen: `braunctl shot imx882` focused at 459 in 1.3 s (fine scores peaking at 464), the photo
sharp (the controller's speaker holes, small print beside it). `BRAUN_DEBUG_AF=1` logs each sweep; set for now in
`/run/systemd/system/braun.service.d/af.conf` (gone on reboot). Not seen yet: close range, refocusing in the
camera app, tap to focus.

### 2026-12-14: factory focus range, black level (`tetris-0043`, `tetris-0044`)

The module's EEPROM (0x50 on bus 8) holds Nothing's calibration; their `cam_cal` (imx882 layout) reads the AF codes
big-endian: macro at 0x1e, infinity at 0x20. On this phone: macro 758, infinity 419. `cmf_cam.c` now reads them at
probe (sensor powered for it) and narrows `focus_absolute` to 319..858 (a margin of 100: facing down, the controller
at 40 cm came into focus at 448, only 29 above infinity), default 419. At stream off the lens goes back to 512 in steps
of 100 and the DW9800W to standby (0x02=0x20), as Nothing's driver does, so it does not knock.

`tetris-0043` read nothing and logged nothing: `seninf_stubs.c` defines `v4l2_ctrl_find()` returning NULL (for
Nothing's seninf debug dumps), and inside the module that stub wins over videodev's. Found with a kprobe in
`lens_range` after re-binding the driver (`echo soc@0:camera-power-test > .../drivers/cmf-cam/unbind`, then `bind`;
the camera came back each time). `tetris-0044` keeps the control's pointer instead. Seen: `imx882: focus calibration:
infinity 419, macro 758` at boot, `v4l2-ctl` shows the range.

braun's sweep steps scaled with the travel; with 319..858 they would have shrunk to 31 and 7. They now follow the
lens's resolution (the travel's end rounded up to whole bits): 64 and 16 here (unit test). Seen: the controller in
focus at 451, the burst in 0.95 s after the shot was asked for (1.32 s over the full travel).

Black level, from frames of 8 lines (37 us) with braun stopped: 64.3 at 1x, 64.7 at 16x, all four channels alike.
braun had 64. In this room braun runs at 7200 lines, 16x and digital 8x; with white balance (R 1.41, B 2.03) and the
matrix, a neutral raw offset comes out as R 1.46, G 0.80, B 3.06 of itself, so the 0.7 left in turned shadows
purple-blue. The profile says 64.7 now; the darkest tenth of the photo went from RGB 2.9/14.5/9.5 to 0.7/8.5/0.8.
At 1x 0.4 too much is taken away, which does not show at the light levels 1x is used in.

Room light during these shots: the white surfaces' raw R/G is 0.145, B/G 0.34 (the stock locus runs from R/G 1.07 at
2300 K to 0.47 at 6500 K), on the rear and the front camera alike, so the light was green and both photos are green;
braun's white balance stays on the locus by design. Guess: an RGB light in the room; not asked yet. Exposure is still
0.6 EV under the target at the longest frame (33 ms at 30 fps) and full gain; not changed.

`braunctl shot ID FILE RAW NOTES` (patch 0003) also keeps the raw frame and how it was exposed.

In Denial's camera app on `tetris-0044` the user pointed at the controller close up, then at something far: "Both
sharp". braun's log for that test: two sweeps, both after a tap (no "the scene changed" line), landing at 424 and 446.
So tap to focus works; the automatic refocus never fired, and no sweep went near the macro code (758), so the near
object was probably not at 10 cm. Guess, not checked: the watch waits for sharpness to hold within 10 % from frame to
frame, which noisy frames at 128x total gain do not do. The debug drop-in is removed again.

### 2026-12-14: first finger enrolled from Denial Settings (`tetris-0036`, `tetris-0037`)

Commits ff5428e, 0df73ac. Seen on the phone:

- fprintd lists one device, "Goodix G3T optical (stock HAL, experimental)". libfprint's `uff` driver needs the
  platform driver named `tee-fp` and `goodix,g3s` among the node's compatibles (`tetris-0036`).
- `cmf-fp-worker` (new, `devices/tetris/fingerprint/cmf-fp-worker/`) speaks phonewave's UFW1/UFF1 worker protocol
  and drives the stock `fingerprint.mt6878.so` through titan2's t2-hal and libdl_bio. It is built on the phone against
  titan2 sources in `/var/tmp/t2fpb`; nothing in the repo builds it yet.
- fprintd's sandbox killed the worker twice: SIGSYS on `mincore` (the bionic loader), then SIGABRT because the
  HAL's libbinder could not open `/dev/binder`. The drop-in `fprintd.service.d/60-cmf-fingerprint.conf` allows both.
- First enrollment failed in the TA: `fpcore_validate_auth_token] token authenticate failed`,
  `GF_ERROR_UNTRUSTED_ENROLL`. The TA wants a HAT signed by Gatekeeper. The user agreed to move the lock PIN into
  the TEE. The old software PIN record is in `/root/pin-backup/` on the phone.
- `cmf-gatekeeper.socket` serves `/run/gatekeeper/worker.sock` with phonewave's Trustonic Gatekeeper worker, which
  talks to `tlTeeGatekeeper` (`07061000…`, TA version 100.260) through `/dev/mobicore-user`. phonewave's binary
  failed with `user_ioctl: unsupported command`: this kernel's `struct mc_ioctl_buffer` has FF-A `tag` and `handle`, so
  `MC_IO_MAP` has another size. Rebuilt against our kernel's `mc_user.h` (`fingerprint/cmf-gatekeeper/`, also
  `-Dtcilen=tci_len`). Setting the PIN in Settings then worked.
- `cmf-fp-worker` takes the signed HAT from Denial's one-enrollment broker (`/run/fingerprint-enroll/enroll.sock`).
  With it the TA logs `enroll start` and no token error.
- Denial's lighting overlay (`presentation`) quit with `DFP1 unavailable`: it found two direct touchscreens, the
  FT3519 and `cmf-vnc touch`. cmf-vnc now creates its touch device only while a viewer is connected.
- The user enrolled a finger: "buggy and slow but works".

Later the same day the user unlocked the phone with the finger, after "around 15 tries to hit it right". Cause
(read in phonewave's `uff-contact.h`): a touch counts only if its first contact point lands in the profile's circle,
then 186 px, the sensor's own size, and leaving it aborts the attempt. The touch axes match the panel (FT3519
0–1079 × 0–2399). The profile now asks for 270 px around the same centre (540, 2109). It is live on the phone in
`/etc/denial/fingerprint.json`, but tmpfiles recreates that file from the boot tail at every boot, so it lasts only
from the next image (`tetris-0038`) on. On `tetris-0038` the user unlocked reliably enough: "Better. Still a little
slow if you look at other things but good enough".

Restarting `denial.service` while fprintd had a verify open left the device claimed ("Device was already claimed")
and every touch ended in "contact cancelled or invalid transition"; a reboot cleared it. Do not restart Denial to
reload `fingerprint.json`; boot instead.

Not yet seen: HBM brightness during capture, whether `dim_layer` is needed.
Guess, not checked: the slowness is the worker loading the HAL (about 115k loader lines, a few seconds) on every
operation, since it is not resident.

### 2026-12-14: panel HBM as `/dev/fp_illumination` (`tetris-0035`); HAL slots; a Denial freeze

Kernel (`tetris-0035`, commit 18624ad, patch `0027`): the s6e8fc3x02 panel driver offers `/dev/fp_illumination`
(perpetua's UAPI, mode 0600). `SET 1` sends `53 E0` and `51 05 F4` and arms a 3 s timeout; `SET 0`, the timeout, close
and blanking restore the backlight level. A backlight change during HBM is kept and applied when HBM ends.

Seen on the phone: the node opens, `GET_INFO` answers `samsung,s6e8fc3x02` 1080x2400 max 3000 ms, `SET 1`/`SET 0`
return 0, the timeout ends HBM, and the brightness slider and sysfs writes still work. Not verified: the brightness
change itself. The light sensor read about 10 lux at backlight 200 and at 2047.

Stock HAL `fingerprint.mt6878.so`, read from the disassembly and confirmed with gdb on a crash:
- `pre_enroll`, `post_enroll` and `get_authenticator_id` are NULL. `t2-fp enroll` jumps to `pre_enroll` and segfaults.
- `reserved[0]` is generateChallenge. It returns 0 and sends the challenge through notify (msg type 7, u64 at +8).
  `reserved[1]` is revokeChallenge, `reserved[2]` getAuthenticatorId, `reserved[3]` invalidateAuthenticatorId.
- The HAL reads touch from `/dev/input` in its own thread. It tries `/sys/panel_feature/hbm_mode` and
  `/proc/touchpanel/fod_mode`, both missing here.

Freeze with the shade's saturation bar (user report "Screen froze", 09:37). Seen:
- No kernel reset and no deniald crash; pid 849 ran on.
- The bar next to brightness in the shade sets the desktop grade's saturation (`desktop_saturation.dart`). The grade
  was saturation 0.44, not saved. Here it runs on the GPU every frame (`denialctl color`: `no_color_pipeline`).
- Gaining the look logs "rebuilding output pools for a display color change". After it, deniald logged a forced DRM
  topology rescan about 360 times a second until the restart (09:37:27 to about 09:45, still running after the grade
  was reset). It never logged "reconfigured native output pools". Stagecraft kept rendering (100 to 10000 frames).
- `systemctl restart denial.service` ended it. With a fresh session, setting the same grade over the control socket,
  also in quick steps, rebuilt the pools once and did not loop.

Guess, not proven: `apply_observed_output_topology` waits while `has_pending_scanout_work()`, re-arms the forced
rescan and returns. Each rescan sets `output_control_dirty`, Flutter draws again, and a frame is always in flight on
the next check, so the rebuild never starts. It needs frames flowing when the look appears (finger on the shade);
not reproduced without touch. This is in upstream deniald (`denial 0.7.1-1`), not in our kernel. Possible fixes: a
CRTC colour pipeline so no rebuild is needed, or a deniald fix upstream. Not done yet.

### 2026-12-14: Kinibi at boot, factory calibration, how fingerprint fits Denial (`tetris-0034`)

Seen on the phone:
- `cmf-kinibi.service` loads `ffa-module` and `mcDrvModule-ffa` after the display (cmf-mainline's order and crash
  guard). `cmf-mcd.service` runs the vendor `mcDriverDaemon` in the vendor chroot with every `.drbin` preloaded. After a
  reboot both are active, and `t2-fp list` through the stock HAL enumerates as root (still segfaults on close).
- Phonewave's own `trustonic-daemon` (from ivan) does not work here. On a clean boot, its FSD2 start kills Kinibi in the
  STH2 driver `07050501…0020` (mcExcep cause 0x12), and every later open session fails with -113. Reboot needed.
- Our Goodix TA has the same UUID as ivan's (`05060000…tabin`) but another build: sha256 `0c6a3cb0…`, ivan's
  `a47d932b…`.
- The stock HAL keeps its calibration as `*_encrypt.dat` under `/data/vendor/goodix`, which is Android's userdata and
  gone since Denial took `userdata`. No persist path appears in the HAL's strings.
- The ROM's overlays (read-only loop mount of `vendor_a`) give `config_udfps_sensor_props = [540, 2109, 93]`
  (center x, y, radius on 1080x2400), a dimming table `config_udfpsDimmingBrightnessAlphaArray`, and the HBM nodes
  `/sys/devices/platform/soc/1401a000.dsi0/hbm` and `/sys/panel_feature/ui_status`.

How it plugs into Denial (read from the sources, not tested):
- Phonewave ships the whole stack and it is installed: libfprint's `uff` driver, then `helper`, then a
  `<Worker>-worker`, plus the `presentation` client. Denial lights the sensor through `denial-fingerprint-v1`. The
  phone's tail names the worker in `fingerprint/sensor.conf` and gives the spot in `denial/fingerprint.json`.
- Denial requires a panel illumination control, `/dev/fp_illumination` (`PanelFd`) or a DRM connector property. Our
  panel driver has neither yet.
- libfprint finds the sensor by bound kernel driver `tee-fp` plus a listed compatible. Our `goodix_fp` does not match.
- Phonewave's `g3s-worker` speaks ivan's TA build and needs a `cali_data.so`; not used.

Factory calibration (user OK for a read-only mount of `persist`, 2026-12-14): `persist` holds no Goodix files, only
Kinibi's storage `mcRegistry/Store_1.tf` (4.9 MB). With a copy of it as the daemon's `--P1` store, the TA logs
`open so(gf_cali_persist.so) success`, `load cali from file success` and `check efuse crc in file success`. With the
empty store it had none of these. `cmf-mcd` now makes that copy once, from `persist` mounted `ro,noload`, and unmounts
it; tested from a clean start. The copy stays on the phone and out of git.

Next: HBM in the panel driver as `/dev/fp_illumination`, from the stock panel's HBM commands. Then a worker that
drives the stock HAL and speaks phonewave's UFW1 protocol. Then a libfprint entry for our driver, and the tail files.

### 2026-12-14: fingerprint HAL talks to the sensor through Kinibi (`tetris-0034`)

The sensor is a Goodix optical in-display reader (TA reports chip `GF_CHIP_SZ_G3T`, version 0x0102), not the FPC the
stock DT pin names suggest. It sits on SPI1, which only the TEE drives (stock DT: `tee-only`).

Kernel (`tetris-0034`):
- FF-A: this firmware's SPMC speaks FF-A 1.0. Mainline's driver announced 1.2 and then listed no partitions (-EINVAL).
  `tools/build-kernel.sh` now builds `ffa-core.ko`/`ffa-module.ko` out of tree with `FFA_DRIVER_VERSION` set to 1.0,
  and cmf-mainline's pinned Kinibi driver as `mcDrvModule-ffa.ko`. Seen: 13 FF-A partitions, Kinibi
  "Kinibi-FFA-A-600a-V015", `/dev/mobicore` and `/dev/mobicore-user`. Loaded by hand with `modprobe` so far (no
  service yet). "Notification setup failed -95" is harmless.
- `devices/tetris/fingerprint/goodix_fp/goodix_fp.c`: our own small driver with the ioctl and netlink (protocol 29)
  interface of Nothing's `gf_spi_tee.c`, which the HAL uses. It powers VFP, toggles reset, keeps the SPI1 clocks on
  for the TEE and passes the IRQ. Touch and display events, which stock got from its touch and display drivers, are
  written to `/sys/class/misc/goodix_fp/event` (`down X Y`, `up X Y`, `ui_ready`, `ui_gone`, `screen_on|off`).
- `devices/tetris/kernel/0026`: MT6369 VFP rail in `mt636x-rf-regulator` (registers from MediaTek's
  `mt6369-regulator.h`). `devices/tetris/cmf-mainline/0008-dts-fingerprint.patch`: VFP, pins, the fingerprint node
  with the SPI1 clocks. Seen on 0034: `/dev/goodix_fp`, VFP enabled at 3.3 V when the HAL opens.

User space (by hand so far):
- `devices/tetris/fingerprint/fingerprint.txt` adds the Kinibi daemon, `mcRegistry` and the HAL closure to the vendor
  root (`t2-vendor-setup` list format).
- `mcDriverDaemon` runs in the chroot with an empty `--P1` registry and `-r` for every `.drbin`. Without the `-r`
  list the TA opens but every SPI transfer fails (Goodix's secure SPI driver is `05070000...drbin`).
- Titan 2's `t2-fp -B -U -l /vendor/lib64/hw/fingerprint.mt6878.so list` loads the stock legacy HAL through
  bionic_translation. Two things were needed: `libgcc_s.so.1` preloaded (Android `libc++` imports the unwinder; Alpine
  has it in the process already, Arch does not), and a host `bionic_AServiceManager_addService` returning 0 (the HAL
  registers an extra AIDL service and otherwise waits for a servicemanager forever). Seen: HAL open,
  `set_active_group` 0, enumerate 0 templates. The HAL's close then segfaults (not looked at).
- TA log: `fail to load otp info from DATA_OTP`, empty calibration store. Guess: stock keeps the sensor's factory
  calibration in `persist`; not read (needs the user's OK).

Not done: Kinibi/daemon services, an enroll (needs the bright spot and HBM under the finger, and touch-down in the
sensor area), the HAT for a trusted enroll (stock gatekeeper is AIDL only), the lock screen.

### 2026-12-13: GNSS engine runs, no fix yet (`tetris-0031` to `tetris-0033`)

Kernel:
- `gps_drv_dl_v051.ko` is MediaTek's GPS data-link driver from the NothingOSS connectivity tree
  (`gps/data_link/plat/v051`). `tools/build-connectivity.sh` builds it after Bluetooth with
  `devices/tetris/connectivity/0002-gps-build-on-7.x.patch`, which covers `class_create`, `strncpy`, `del_timer` and
  the void `remove`. The SiP call number (0x537) comes from `devices/tetris/gps/gps-sip.h`. `cmf-wifi-calibrate` loads
  it after Wi-Fi.
- DT (`devices/tetris/cmf-mainline/0007-dts-gps.patch`): `gps@18c00000` from the stock DT. 0031 had it in `/soc`;
  0032 had it at the root, where Titan 2 has it. LK filled `emi-addr` in neither. LK's strings name
  `/soc/gps@18c00000` and `conninfra_smc_set_gps_emi_addr`; why it skips ours is not known.
- 0033 hardcodes `emi-addr` 0x86a00000, size 1 MiB. LK's mblock `consys_emi_reserved` is 0x85e00000 + 0xd00000 and
  connsys uses the first 0xc00000. Guess: the rest is GPS. Seen on 0033: dmesg "emi_addr 86a00000", the DMA buffers
  map, `/dev/gpsdl0`, `/dev/gpsdl1` and `/dev/gps_emi` appear.
- Reading LK's log_store in DRAM through `/dev/mem` reset the phone, like the efuse read before. No more `/dev/mem`.

User space, Titan 2's way (`tools/build-gnss.sh`, builds on the phone):
- `cmf-vendor.service` (`cmf-vendor-up`) builds a bionic chroot in `/var/lib/cmf-vendor` once, from the phone's own
  `system_a` and `vendor_a`, read-only loop mounts of `super`. It binds `/dev`, `/proc` and `/sys` at every boot.
  `cmf-vendor-propd` and `cmf-vendor-logd` are Titan 2's property service and log writer.
- `cmf-mnld.service`: stock `mnld` in the chroot behind `t2-initsock`, after `/dev/gpsdl0` appears. It fetches EPO
  (MediaTek's orbit predictions) first. `t2-epo-fetch` needed `grep -a`: GNU grep takes the server's `.MD5` file for
  binary.
- `cmf-gnss.service`: `t2-gnssd -r /var/lib/cmf-vendor -S` loads the stock `gps.default.so` through bionic_translation
  and serves NMEA on `/run/t2-gnss/nmea.sock`. bionic_translation has to be built with GCC: with clang/lld its
  `__start_` section symbols stay undefined.
- `devices/tetris/gps/00-base.props` replaces Titan 2's board properties (the first file wins in the merge).
- GeoClue reads the socket (`/etc/geoclue/conf.d/99-cmf-gnss.conf`, after phonewave's `90-dmail.conf`, whose socket
  is a Pixel modem's).

Seen after a reboot: all five services start. `mnld` reports chip 0x6878, A-die 0x6637 (MT6637, L1 and L5), engine on,
session begun. Sentences arrive once a second with correct UTC; AGC values are nonzero (2707 to 6989). In 10 min, with
the phone indoors and before EPO was installed: no satellites (no `GSV`, empty `GSA`, fix quality 0). GeoClue's
`where-am-i` gets a client, opens the socket, and returns GeoIP only (25 km). **Not yet known:** whether a fix comes
under open sky. Antenna LNAs: GPIO143/144 have `GPS_L1/L5_ELNA_EN` functions; both are still in mode 7 and unclaimed,
since our DT has no GPS pinctrl. Guess: the connsys firmware drives them. Check this first if open sky gives nothing.
Harmless `mnld` errors: no `/dev/gps_pwr`, `/dev/gps2scp` (modules not built) or `mtk_mnl2agps` (no AGPS daemon).

denial-portal crash (Denial bug, not ours):
- Seen: `denial-portal` died with SIGILL each time GeoClue's bus name changed owner. That happens on a restart, or
  when GeoClue exits after 60 s idle and comes back on demand. The portal also serves Settings' colour scheme and accent.
- Cause: the agent thread runs `ldp x8, x8, [x29, #-0x70]` (vaddr 0x119384 in the shipped binary). Two loads into
  one register is CONSTRAINED UNPREDICTABLE in ARMv8, and these cores raise undefined instruction. A compiler
  problem in Denial's build; not reported upstream.
- Workaround here: `geoclue.service.d/cmf-stay.conf` starts GeoClue at boot with `--timeout=0`.
  `denial-portal.service.d/cmf-restart.conf` restarts the portal on failure. Seen after a reboot: GeoClue up, the
  portal registered as its agent, `where-am-i` ran and the portal stayed up.

Charger: `cmf-charger.timer` re-fires every minute (seen: last run 6 s before, next in 53 s); battery at 98 %.

### 2026-12-13: CPU thermal (`tetris-0029`, `tetris-0030`); charger limits

LVTS, the SoC's temperature sensors:
- The driver is MediaTek's `soc_temp_lvts.c` from Nothing's tree (same pinned commit as the haptics), built out of
  tree as `cmf_lvts.ko` with `devices/tetris/lvts/0001-build-on-7.x.patch`. The patch covers the 7.x trip callback,
  drops the two calls into MediaTek's `thermal_interface` module, makes zones optional and loads the calibration from
  firmware.
- Calibration: stock reads 21 efuse words through `mediatek,devinfo`, a copy of the efuse that LK hands to Android as
  `atag,devinfo` in `/chosen`. That copy does not reach our kernel. Reading the efuse block (0x11f10000) through
  `/dev/mem` reset the phone (seen once, uptime 7 s afterwards). `tools/build-kernel.sh` now takes the words from
  `vault/phone/lk.dtb` into the boot tail as `firmware/cmf-lvts/efuse.bin`, so they stay out of git. Seen in the data:
  golden temperature 58 and count_r 14254 to 14660, close to the driver's defaults. Word 22 (GPU count_rc) does not
  exist in the four cells, so stock reads 0 there as well.
- DT (`devices/tetris/cmf-mainline/0006-dts-lvts-cpu-thermal.patch`) adds the LVTS node at 0x10315000, 0x10316000 and
  0x13ff0000, with IRQs 218, 219 and 277. It adds zones `soc-max` (sensor 0, the hottest of the 24), `cpu-big` (1),
  `cpu-little` (9) and `soc-top` (15), and `#cooling-cells` on cpu@0 and cpu@100.
- `soc-max` throttles both cpufreq policies from 85 °C (step_wise) and is critical at 115 °C. The LVTS hardware reset is
  at 119 °C.
- `CONFIG_CPU_FREQ_THERMAL` was off; 0029 had zones but no CPU cooling devices. It is on from 0030.
- Seen on 0030:
  - Idle readings are 35.5 to 36.1 °C, with `gpu-thermal` at 38 °C.
  - Load test, all 8 cores busy for 4 min: `soc-max` went from 38 °C to 85.7 °C in 15 s. It then held at 83 to 91.6 °C
    while policy0 dropped 2.0 to 1.8 GHz and policy4 2.5 to 2.3 GHz. No reset, no oops.
- Sensor 24 (GPU controller) returned "No data available" on 0029. Guess: its power domain was off. It has no zone
  since 0030; `gpu-thermal` covers the GPU.
- Throttling is slow: a 1 to 2 step drop held about 88 °C. Fine for now, worth a power_allocator look later.

Charging (the user: "not charging past 88"):
- Seen: the MT6375 charger stopped at 4.35 V, which is its reset value (register 0x125 = 0x2d) and 88 % on the stock
  curve. It ran at 500 mA charge current (0x126) and 1000 mA input. Stock, from Android's DT: `battery-cv` 4.49 V,
  `ac-charger-current` 2.05 A, `ac-charger-input-current` 1.5 A.
- `cmf-charger.service` with `cmf-charger.timer` (every minute, since plugging in may reset it) sets 4.48 V, 1.5 A
  charge and 1.5 A input over I2C. It needs `i2c-tools`, installed by hand.
- After setting it: charging resumed at 4.36 V, +495 mA. On the PC port the net current is about +580 mA: the port reads
  as SDP (BC1.2 status 13) and MIVR regulation is active (CHG_STAT1 bit 7), so the PC port is the limit there. Not
  yet tried on a wall charger.
- Missing: battery temperature, so there are no JEITA limits (stock lowers voltage and current when cold or hot).

Clipboard under Droidloom: copying in Bitwarden reaches the Linux clipboard (ext-data-control bridge), and Ctrl+V pastes
it in Discord (user). Long-press selects text and shows the handles, but no Cut/Copy/Paste toolbar appears (seen in
Android Settings' search). Cause, from logcat: Android 17 has `android.permission.flags.system_selection_toolbar_enabled`
(read-only, on), so apps ask `SelectionToolbarManagerService` to draw the toolbar through SystemUI's
`SysUiSelectionToolbarRenderService`. Droidloom's SystemUI (`/system_ext/priv-app/SystemUI`) has no such service
("Unable to start service ... not found", `pm query-services` empty). The service only falls back to the in-app toolbar
on TV and watch builds. Each long-press also logs `scene turned down: invalid layers` in droidloom-wayland. The proper fix
belongs in Droidloom's image (droidloom-image 0.1.0-66); not reported upstream. Fixed on our side 2026-12-14
(our own render service, see the log entry of that day).

### 2026-12-13: surfaceflinger oops fixed; Aurora Store (`tetris-0028`)

The 114 s oops on 0027:
- `fixup_exception` faulted inside `ex_handler_load_unaligned_zeropad`. It re-read the address that `sized_strscpy`
  had faulted on (`0x100000`), all of it unmapped. So the real fault was a bad string pointer from
  `SYNC_IOC_FILE_INFO`.
- Of the fence types in this kernel, only `drm_sched_fence_get_timeline_name` follows a pointer that can dangle:
  `fence->sched->name`. Panthor frees a scheduler with each group.
- Seen after the oops: Android's framework restarted, and the first `droidloomctl install` failed ("Broken pipe").

`kernel/0025-drm-sched-no-scheduler-name-for-a-signaled-fence.patch` names a signaled fence without touching its
scheduler. Seen on 0028: no oops through Android boot, three app launches and an APK install (watched for about
2 min of use so far).

Aurora Store 4.8.4 (F-Droid `com.aurora.store_76.apk`, F-Droid's PGP signature checked) is installed with
`droidloomctl install`. The anonymous login works, and it lists Play apps. The user turned on Android's "Install
unknown apps" for Aurora. Discord (Play beta 358.14, 256 MB) then installed through Aurora, and
`droidloomctl launch com.discord` opens its welcome screen. Logging in needs the user. Voice through Droidloom is
untested. Still no oops on 0028 after the install.

### 2026-12-13: Android apps run under Droidloom (`tetris-0027`)

The user force-restarted the phone (power key) out of the stalled shutdown, and `tetris-0027` went on. Right after the
flash, one boot lasted 6 s and reset by itself. The next boot came up normally; cause unknown.

Seen on 0027:
- No Wi-Fi oops after `droidloomctl start`. `dlh1000` (10.177.0.1/30) is up next to `wlan0`. SSH stays up.
- `droidloomctl launch com.android.settings` opens Android Settings full screen, rendered on the Mali GPU.
  Taps work: Network & internet opened and shows "Internet: Droidloom".
- Play Store opens and shows "Updating Google apps…" with a moving progress bar, so Android reaches the network.
  Signing in needs the user.
- Exported apps: Files, Settings, Play Store. Autostart (`droidloom.service`) is enabled again.

New oops at 114 s, in `surfaceflinger` (Android's):
- The trace: `ioctl`, then `sized_strscpy`, then `fixup_exception` itself faults at `0x100000`.
- The only `strscpy` on an ioctl path that fits is `sync_file`'s fence info, which copies the fence's driver and
  timeline names. That is a guess.
- Afterwards there were no RCU stalls and no hung tasks, and Android kept drawing. Not fixed yet.

### 2026-12-13: Droidloom boots Android; the Wi-Fi driver oopses (`tetris-0026`, `tetris-0027`)

`droidloomctl start` first failed: "stat auxiliary graphics device: No such file or directory". Its Mali backend
(`drm_dma_heap`) needs `/dev/dma_heap/system`. `tetris-0026` adds `CONFIG_DMABUF_HEAPS` and `CONFIG_DMABUF_HEAPS_SYSTEM`.

Seen on 0026: `/dev/dma_heap/system` exists, and Android booted ("Droidloom is running; Android is ready").
`droidloomctl launch com.android.settings` then hung, and no Android window showed. After that, SSH stopped
answering: TCP connects, no banner. sshd logs "drop connection ... MaxStartups", and 20+ `sshd-session` and `mdnsd`
sit in D state.

Read through kitty over VNC: the kernel oopsed at 58 s.
- The trace: `netlink` RTM_NEWADDR, `__inet_insert_ifa`, `netdev_event` [wlan_drv_gen4m_6878],
  then `kalSetNetAddressFromInterface`.
- The task held `rtnl_lock` when it died, so every later netlink user blocks.

The driver's `netdev_event` (gen4m `os/linux/platform.c`) takes any device whose name starts with `wlan` or `p2p` as its
own. It reads a `GLUE_INFO` pointer out of that device's private data. Guess: the address went onto a device Droidloom
made for Android with such a name.

`devices/tetris/connectivity/0001-wlan-netdev-event-only-own-devices.patch` returns early unless the device has an
`ieee80211_ptr`. The driver sets one on all its devices: `gl_init.c`, `gl_p2p.c`. `tools/build-connectivity.sh` applies
the patch. `tetris-0027` carries the fixed module. It is not flashed: SSH was gone. `systemctl reboot` from kitty then
stalled in shutdown, with ping answering, no VNC and no SSH.

Droidloom's user service is disabled for now (`systemctl --user disable droidloom.service`) so it cannot hang the next
boot before 0027 is on.

Note for VNC typing: the compositor drops shifted keys (`|`, `:`, `>`). Use backticks and `--grep`, not pipes.

### 2026-12-13: resets under load were protected memory (`tetris-0025`)

The phone reset with no kernel log in these cases:
- cargo builds;
- pacman installing Droidloom (several times);
- a bulk `grep` over the vendor partition;
- a stress run.

The ramoops console holds an old record and was no help.

Ruled out on 0024:
- the systemd hardware watchdog: still reset with it off;
- CPU heat: 8 cores at full load for 3 min, no reset, `gpu-thermal` 56 °C;
- 2 GB of writes alone, 2.5 GB of reads alone, and CPU plus writes together.

Seen: one process filling RAM reset the phone every time. The repro is `memfind.py`, which touches 64 MiB at a time and
prints each chunk's physical pages from `/proc/self/pagemap`. The last chunk reported ended at `0x77bfffff`. The next
one runs into `0x7b800000`, which is stock's `mblock-18-platform_mtksmmu_protpgd` (40 MiB).

LK moves that node in the DT it hands us (to `0xf9e00000`, 66 MiB, as in cmf-mainline's DTS). On our boots,
`0x7b800000` was in System RAM. So the stock address is still protected, guessed to be done by firmware before LK.
`cmf-mainline/0005-dts-reserve-stock-protpgd.patch` reserves it `no-map` under a name LK does not rewrite.

Seen on 0025: `7b800000-7dffffff : reserved`. Three fills to 5.6 GiB passed, the last in the middle of the stress
run (8 cores, 4 GB of writes, image reads); uptime 32 to 156 s, no reset.

Droidloom 0.1.0-66 (`droidloom-runtime`, `-image`, `-gapps`; `-base` 0.1.0-49) is installed from its pacman repository
(`/etc/pacman.d/droidloom.conf`, unsigned over HTTPS, as its `install.sh` sets up). Not started yet.

### 2026-12-13: microphone for calls and VoIP; resets under load

Microphone (`tetris-0024`, rootfs only):
- The main mic (`pro-input-1`, AUX0) hears the speaker. A 1 kHz tone at amplitude 0.1, with media volume at
  31 %, read about 22 of 32767 at `PGA1 Volume` 2 (+12 dB). It read 87 at 4 (+24 dB, the maximum).
  `cmf-audio-mixer` now sets 4.
- `pro-input-2` delivered no frames.
- `/etc/pipewire/pipewire.conf.d/60-tetris-voice.conf` loads WebRTC echo cancellation with the speaker's monitor as
  reference, noise suppression and automatic gain. Its output, `voice.source` ("Microphone"), is the default source.
- Seen: during the tone the raw mic read 87, and `voice.source` read 0.1–4.5.
- Not separated: a steady tone is also removed by noise suppression.
- Not tested: speech, the gain on a voice, the earpiece, and a call (the `Voice Call` PCM needs the modem).

Resets under load: found and fixed in `tetris-0025` (see the next entry). The CPU cap and the watchdog change
tried on the way are removed again.

### 2026-12-13: ringtone, call vibration, touch sounds, credits (`tetris-0023`)

Denial's Settings greys out Ringtone, Vibrate for calls and Touch sounds ("fixed"). Nothing in Denial reads them.
This phone now runs patched copies of Settings and calls-manager. `tools/build-apps.sh` builds them on the host,
cross-compiled with the phone's libraries in `out/rust/phone`, and installs them to `/usr/local/bin`:
- `devices/tetris/apps/settings-tetris.patch` (denial-apps `a4d55b69`, as in denial 0.7.1) makes the three rows
  editable. Settings stores them in `~/.local/state/denial/settings/values.json`. About Denial gets a "This phone"
  section, read from `denial/credits` in the boot tail.
- `devices/tetris/apps/calls-manager-ringtone.patch` (phonewave `7fc169f5`): while a call rings, calls-manager loops
  the chosen ringtone (`pw-play --media-role=Phone`). It vibrates only with "Vibrate for calls" on.
- `devices/tetris/sounds/make-sounds.py` synthesises the four ringtones and the touch and key clicks at install
  time (`tools/install-rootfs.sh`), to `/usr/share/sounds/denial-phone/`.
- `cmf-touch-sounds.service` watches hapticd's `PlayPattern` calls on the system bus. For each single 15 ms pulse it
  plays `touch.wav`, if Touch sounds is on. It also plays a ringtone once when a new one is picked.
- The Settings desktop entry is overridden in `/usr/local/share/applications`, and `DENIAL_SETTINGS_BINARY` is set
  for the session. The home icon starts the desktop entry's `Exec`, not the variable.

A full cargo build on the phone (`--jobs 6`) reset it at about 520 s. The ramoops console of the next boot shows
nothing about it. Cause unknown; the builds now run on the host.

Seen on 0023, over VNC:
- The three rows are editable, and a toggle and a pick are written to `values.json`.
- Picking Pulse starts a playback (PCM running).
- A home-screen swipe gives a 15 ms `PlayPattern`, and with Touch sounds on the PCM starts.
- About Denial lists taynotfound under "This phone". `tetris-0024` changes only the credit, to "Tay Maerz
  (taynotfound)" with taymaerz.de, as the user asked; its tail file was read back on the phone.

Not seen:
- nobody has heard the sounds;
- an incoming call (no modem in dmail yet), so the ringtone in calls-manager is tested only by its unit test.

Taps inside apps (GPUI) ask for no haptics, so they make no click. The shell's gestures, launcher, lock screen and
keyboard do.

### 2026-12-13: vibration driver (`tetris-0020` to `tetris-0022`)

The haptic IC is an ICS RT6010 (stock node `ics,haptic_rt` on I2C0 at 0x5f, enable GPIO 74, IRQ GPIO 9).
Nothing's GPL driver is at `drivers/misc/haptic/` in `NothingOSS/android_kernel_device_modules_6.1_nothing_mt6878`
(`mt6878/Tetris/u`). `tools/build-kernel.sh` fetches it at commit `957dac18…`, strips CRLF, applies
`devices/tetris/haptic/0001-build-on-7.x.patch` and builds `haptic.ko`. The patch:
- gpiod instead of `of_gpio.h` (DT properties `en-gpios`/`irq-gpios`);
- `hrtimer_setup`, `strscpy`, the one-argument probe, `calc_vm_flag_bits(NULL, …)`;
- an OF module alias, so udev loads it;
- `activate` re-enabled (Nothing returned early there; Android played through RichTap);
- `gain` parsed as decimal, as it is printed, at most 0x80.

`cmf-mainline/0004-dts-haptics.patch` adds the node as `vibrator` (stock: `vibrator_nt`), because hapticd's
sysfs backend expects `/sys/class/leds/vibrator`. `haptic_config.bin` comes from the phone's vendor firmware.
The tail has `hapticd/config.json` (sysfs, gain 0..127) and a hapticd drop-in that waits up to 15 s for the LED device.

Seen on 0022: the module loads at boot, and the chip ID reads 0x6b. f0 reads 232.4–232.7 Hz (stock cmdline
`haptic_f0=2338`), and the LRA reads 28.2 Ω. hapticd finds `builtin sysfs intensity=true` at 4.4 s.
`hapticctl vibrate` sets gain 127 at 1.0 and 38 at 0.3; `hapticctl pattern` plays. While playing, the chip's
`state` is 1, and the done IRQ (EINT 9) fires when the waveform ends.
Not seen: nobody has felt it yet. Taps in Denial, and the ring and unlock patterns, are untested.

### 2026-12-13: camera colour from the stock tuning (no image yet)

The stock vendor partition is still in `super` (`vendor_a`, ext4, at sector 5711440). Mounted read-only on the phone
through a read-only loop device. MTK keeps the camera tuning there as SQLite databases under
`/vendor/bin/crossbuild/DataSet/SQLiteModule/db/`. Copies are in `vault/phone/vendor-files/camera/` (not in git).

Decoded (observed layouts, no headers available):
- AWB (`awb/mt6878/ParameterDB_awb.db`, table `awb_groupnormal_Param`, rows `IMX882`, `GC16B3C`): column
  `calibrate` holds 63 int32. From index 32: (R, G, B) gains, 512 = 1.0, for strobe, horizon, A, TL84, CWF, DNP,
  D65, DF. D65 matches `d65gain`. `cct` holds 2300, 2850, 3750, 5100, 6500 K.
- CCM (`tuning_DB/<sensor>_mipi_raw/mt6878/ISP_param.db`, column `fwccm`): 36 records of 372 bytes, two distinct
  sets (full and softer). Word 0 is the count (5). Coefficients are signed 13-bit in 16-bit halves: M00/M01 at
  words 2+k, M02 at 12+k, M10/M11 at 22+k, M12 at 32+k, M20/M21 at 42+k, M22 at 52+k. Rows sum to 512. The
  light of each matrix comes from the R gains at word 62+k and the B gains at word 82+k: horizon, A, TL84, CWF, D65.
- Lens shading (`lsccapct0..3tbl`, 32 KiB each, 17x17 grid per `lscconfig`): not decoded.
- Orientation: not in the DT or `dtbo`; set in code in `libmtkcam_metastore.so`. Not found.

`devices/tetris/boot/tail/braun/{imx882,gc16b3c}.toml` hold the locus (horizon, A, DNP, D65) and the four full
matrices. Rotation is a guess (MTK's default: back 270, front 90 in braun's terms).

`tetris-0019` (sha256 `67d4e7a5…`): the driver reports BGGR (`SBGGR10`/`SBGGR16`) for both sensors. Seen with
a debug braun that logs its grey: under a warm lamp the raw means were R/G 0.26, B/G 1.08 (rear) and 0.30, 1.55
(front), which fit the stock locus only with R and B swapped. With RGGB braun put the red gain on blue pixels
(photos cyan). With 0019, under the user's green lamp, both cameras give green photos and a red LED is red.

Under the same lamp set to white, photos lean magenta (wall green about 12% below red and blue). The debug grey:
rear R/G 0.665, B/G 0.724 (stock locus near 5100 K: 0.575, 0.581), front 0.657, 0.664. The ratios stay flat from
very dark frames to normal ones, so the black level is right. The user says the lamp's white looks magenta by eye,
so this is taken as the lamp, not the calibration. Not yet checked under daylight or a known white source.
`/etc/braun` removed from the phone: the files come from the boot tail now.

Earlier, seen: `braunctl list` shows both cameras "tuned: 4 locus points, 4 matrices", turned 90 and 270, and shots work.
The room was dark, so colour and rotation are not checked yet. 

Also seen: during a recursive `grep` over the mounted vendor image, the phone reset ("Unhandled 64-bit el1h sync
exception on CPU2, ESR 0x92000000 -- DABT (lower EL)" as the last journal line). Cause unknown; it came back by
itself.

### 2026-12-13: Wi-Fi and Bluetooth back, camera in the build, VNC (`tetris-0017`, `tetris-0018`)

Flashing is now done from Linux on the phone: `tools/flash-boot.sh NNNN` copies the image over SSH, writes `boot_a`
with `dd`, reads it back, then reboots through `/proc/sysrq-trigger`. Reason: a reboot to the bootloader through
systemd hung twice in shutdown (session scope stop timeout, then "watchdog0: watchdog did not stop!"), and the user
had to force the phone into fastboot by hand. fastboot is the fallback for when Linux does not boot.

`tetris-0017` (sha256 not recorded):
- Seen: Wi-Fi connects again; `conninfra` no longer oopses. Cause of the 0016 oops: vendor modules built before
  the 0016 config change (CMA, media) were linked against the new kernel. `tools/build-connectivity.sh` now hashes
  `autoconf.h` and rebuilds each vendor tree when it changes.
- Seen: the camera module loads at boot ("camera ready: imx882, gc16b3c"). `tools/build-kernel.sh` builds
  `cmf_cam_drv.ko` and generates the sensor tables from the vendor sources; braun's sensor profiles moved into the
  rootfs overlay (`/usr/share/braun/sensors/`).
- Seen: Bluetooth broken. `BT_open` oopsed every 20 s when `cmf-bluetooth` opened `/dev/stpbt`. Cause: `make
  clean` does not follow the `6878/btif` symlink, so the btif objects were from before the config change, and
  they read `hci_dev->open` at 0x1510 while the rebuilt `btmtk_main.o` stored it at 0x1518 (KCFI then trapped on
  the NULL). The clean step now deletes objects itself, through symlinks.

`tetris-0018` (sha256 `a7b7409f…`), same sources, clean vendor build:
- Seen: no oops, Wi-Fi connected, `hci0` up through `cmf-bluetooth`, a scan finds 15 devices, camera ready.

VNC: `cmf-vnc` (`/usr/local/bin`, started by `cmf-vnc.service`) serves the screen on 10.77.71.2:5900, no password,
USB network only. Frames from `grim` at half size, the pointer as a uinput touchscreen, keys as a uinput keyboard.
Seen: frames match the screen, taps open apps.

Not done: braun's patched binary is still installed by hand; camera tuning; Vulkan import crash.

### 2026-12-13: V4L2 camera driver, photos through braun (`tetris-0016` + `cmf_cam_drv.ko`)

`tetris-0016` adds CMA (96 MiB), the media/V4L2 core as modules, and the CAMSV IRQ and sensor GPIOs to the
camera node. `devices/tetris/camera/cmf_cam.c` (was `cmf_cam_tm.c`) is now a V4L2 driver, built out of tree into
`cmf_cam_drv.ko` and loaded by hand:
`modprobe -a videodev mc videobuf2-dma-contig videobuf2-v4l2; insmod cmf_cam_drv.ko`.

Seen on the phone:
- Graph `mtk-seninf`: `imx882 8-001a` and `gc16b3c 4-0010` -> `seninf` -> `camsv` -> `camsv video` (MPLANE,
  vb2-dma-contig). `braunctl list` finds both cameras with the right size, line time, exposure and gain ranges.
- Python MMAP client (`v4l2cap.py`, scratch): 2048x1152, 28-30 fps, sequence counts up, IRQ-driven
  (SPI 0x28b, DONE_STATUS 0x348 bit 16).
- First frames all zero. Only the first SMC sync (0xbb00ffa6) of our M4U table took; the hypervisor returned 0
  for the next buffers and SMPU logged violations. Fix: sync the whole 0x40000000-0xffffffff identity range once at
  probe. All five probe addresses then translate, and SMPU stays clean. Shortcut: camera DMA can reach all low DRAM.
- Sample position: with FORMAT_TAG 0xf the 10-bit sample sits in bits 15..6 (dark frame: values in steps of 64
  around 64 << 6; test-pattern values match). The driver now offers `SRGGB16`. A sweep of FORMAT_TAG 0x10-0x1e
  while streaming hung the phone (reboot, no log); do not repeat.
- braun (Denial's camera service) assumes bits 13..4. Patched to take `sample_shift = 6` from the sensor profile
  (`devices/tetris/camera/braun/0001-mt6878-camsv-sample-shift.patch`), cross-built (upstream rustc 1.100.1 with
  the aarch64 std, linked against the phone's glibc) and installed over `/usr/bin/braun{,ctl}`. The packaged
  binaries are kept as `/usr/bin/braun{,ctl}.pkg` on the phone.
- braun segfaults when it imports the CAMSV buffers into Vulkan (packaged and patched binary alike). With
  `BRAUN_CPU=1` (drop-in in `devices/tetris/rootfs/etc/systemd/system/braun.service.d/`) it works:
  `braunctl shot imx882` and `braunctl shot gc16b3c` give real photos with auto exposure (16-frame merge). Colour
  untuned (rear slightly magenta).
- Unrelated, seen on every boot of `tetris-0016`: `conninfra` oopses in probe (`string+0xb8`, after
  "failed to parse 'coex_wmt_epa_elna'"), `cmf-wifi: failed (139)`, so no Wi-Fi.

Not done:
- `cmf_cam_drv.ko`, the sensor tables (`/usr/lib/firmware/cmf-cam/`) and the braun profiles are copied by hand; the
  build does not produce or install them yet.
- Vulkan dma-buf import crash, colour tuning, rotation values, the Camera app.

### 2026-12-13: first rear-camera frame, IMX882 over C-PHY (`tetris-0015`, module only)

Seen on the phone:
- Wiring from the stock DT and Nothing's `imx882mipiraw_Sensor.c`:
  - i2c-8 at 0x1a, `seninf-csi-port-1`, C-PHY with 3 trios. MCLK is CAMTG2 on pin 93, func 1.
  - Power order: reset GPIO25 low, then AFVDD GPIO1, AVDD 22, DVDD 21, DOVDD 23, then reset high.
  - Scripts: `cmf_cam_mclk.ko rear=1`, then `cam-power.sh rear` (renamed from `front-sensor-id.sh`).
  - 0x0016 reads `82 02 11`.
- Sensor tables via `sensor.py` (renamed from `gc16b3c.py`, now takes bus and address): init (951 regs),
  then slim_video (103 regs, 2048x1152).
  - Mode choice: preview 4000x3000 would need a 15 MB buffer, and the phone has no CMA.
  - custom2 sets 0x0114 = 3 (4 trios), which does not fit this port.
- Module: `csi=1 port=1 cphy=1 lanes=3 pixrate=741940000 width=2048 height=1152`, then `0x0100 = 1`.
  - CSI MAC IRQ status 0x00210324, the same as the front.
  - Cammux 0 CHK_RES 0x04800800 (1152 x 2048).
  - Mux 0 SIZE reads 0x05a00a00. That is more than the image; probably other data types (embedded/PDAF),
    not checked.
  - CAMSV DONE.
- Face up (lens on the table): black level, 61-69.
- Turned over at the driver's exposure (0x06f0 of 0x0718 lines at 120 fps, about 8 ms): still near black in this
  room.
- Seen working:
  - Sensor test pattern (0x0601 = 2) comes through with values 0-1023.
  - With frame length 0x1c60, exposure 0x1c20 (about 30 fps) and gain 0x3800 (8x by the driver's
    16384/(16384-code)), the frame shows the room (wall, picture frame): 2x2 means 69/97/97/76.
  - Change frame length and exposure inside grouped hold: 0x0104 = 1 ... 0x0104 = 0.
- After the init table, 0x0218 and 0x3015 read 0. The driver sets them to 1 and 0x40 when it leaves test-pattern
  mode. Setting them made no visible difference.
- QSC (quad-Bayer calibration from the EEPROM) and mirror/flip are not written. AE/AWB: none yet.

### 2026-12-13: first front-camera frame (`tetris-0015`, module only)

Seen on the phone:
- `cmf_cam_tm_drv.ko csi=1 width=2304 height=1296` sets up CSI port 0 as 4-lane D-PHY (vendor `_set_csi_mipi`, all
  defaults: settle from the 100 ns formula at SENINF_CK 312 MHz) and routes SENINF_1, mux 0, cammux 0 to CAMSV A,
  with the same pixmode 3 / filter 1 / m4u 3 as the test pattern.
- Sensor: `devices/tetris/camera/gc16b3c.py` (now `sensor.py 4 0x10`). Power with `front-sensor-id.sh` (now
  `cam-power.sh front`, after `cmf_cam_mclk.ko`). Then write
  the init table (247 regs), then the 2304x1296 table (358 regs), then load the module, then `0x0100 = 1`.
  - With only the mode table, the lanes stay in LP-11 (CDPHY_RX_ANA_AD_0 0x333 / 0x33) and the CSI MAC counts
    nothing. The init table is needed first.
- Result:
  - Mux 0 SIZE 0x05100900 (1296 x 2304); CSI MAC packet count 0x0511.
  - CAMSV DONE, all 3732480 bytes written.
  - At the default exposure (0x648 lines, 1x) the frame is at black level (64). With exposure 0xe30 and gain 8x
    (0x0204 = 0x20), it shows the room (wall, picture frame). The 2x2 means put G at (0,1)/(1,0).
- The buffer is MediaTek bit-packed RAW10, not MIPI packing: pixel x is bits 10x..10x+9 of the row read as one
  little-endian number.
- Not done: AE/AWB, the Bayer phase (R/B unconfirmed), a V4L2 driver, the rear IMX882.

### 2026-12-13: camera capture path (`tetris-0015`)

- `tetris-0015` (sha256 `348b4610…`) on `boot_a`, boots. Patch 0003 gives the `camera-power-test` node both camera
  domains (cam-main, csi-rx) and 13 clocks: cam, seninf, camsv, cam2mm0/1, camsv-con, cam-vcore smi-apb, larb14,
  camtg, camsv-a, top seninf/seninf1/camtm. `cmf_cam_power.c` attaches the domain list.
- New test module `devices/tetris/camera/cmf_cam_tm.c` (+ `seninf_stubs.c`, linked with the vendor
  `mtk_cam-seninf-hw_phy_3_1.c`): SENINF_1 test model -> mux 0 -> cammux 0 -> CAMSV A tag 0 -> coherent buffer,
  debugfs `cmf-cam/status` and `cmf-cam/frame`. Params width/height/fmt/pixmode/dt/filter/tmw/tmh.
- Seen on the phone:
  - larb14 NON_SEC_CON ports 0/1 read 0x1 (MMU on) after power-up; the module clears bit 0, larb then idle (STAT 0),
    OSTDL 0x7f7f.
  - The SMI path also needs larb13, larb29, mraw and the cam_vcore c2mm0 DCM gate open (stock DT sub-common1 clocks);
    the module opens them by hand for now. Without them larb14 STAT stayed 1.
  - CAMSV config latches (inner == outer), SOF seen, but ERR_STATUS 0x600 (overrun + DB load) at once, no DONE, buffer
    untouched, FRMSIZE_ST 0. Same with buffer above and below 4 GiB, filter 0/1, TM 640x480 or vendor default size.
  - SENINF mux 0 SIZE reads hsize 0xbd50, vsize 0; frame monitor (mux +0xa8..0xbc) H valid 218074 / blank 173,
    V valid 172 / blank 218075 clocks. Hsync/vsync polarity bits and forcing mux ready change nothing.
    So the mux never sees a line end from the test model; the stall is upstream of CAMSV.
- Later the same day, seen:
  - With mux pixel mode 2 or 3 (4/8 pixels per clock) the test model gives clean frames: mux 0 and cammux 0 read
    640x480 (0x01e00280). In 1-pixel mode the mux never gets a line end. With `filter=1` (VC/DT on, cammux tag 0 on
    DT 0x2b) CAMSV counts 640x480 (FRMSIZE_ST_R 0x028001e0), ERR 0, DONE set, WCNT counts up per enqueued buffer.
  - The buffer stays untouched. The larb14 monitor (+0x400..0x41c, port 1) counts 0x5dc00 = 384000 bytes, one whole
    frame, so the writes leave the larb.
  - The non-secure SMPU at 0x10351000 latches a violation exactly when capture runs (clean before insmod):
    e00 0x2204, AID e18 0xc1, region e20 0, e0c 0x80000000, e10 7, e28 0x1e055.
  - Reading the EMI MPU at 0x10226000 hangs the bus (watchdog reboot). Do not read it.
- Guess, not checked: the SMPU refuses DRAM writes from multimedia masters that bypass the IOMMU (display larbs run
  in bypass too but only read). Stock always routes the camera through `disp_iommu` (0x1e802000, M4U, page table
  0xc0000000 left by LK). Next: bring up that IOMMU (kernel has `CONFIG_MTK_IOMMU`, closest match
  `mediatek,mt8189-iommu-mm`) and map the capture buffer through it.
- Tried `m4u=1/2` (module param): write our own 1 MiB identity table into disp_iommu +0x0, invalidate all, and
  optionally set larb14 port 1 MMU_EN. +0x0 read 0xc0000007 before and 0x7b900000 after writing 0x4257c000, so it
  is not a plain page-table base on this chip (or the secure side owns it). Nothing written, same SMPU violation.
  Display unaffected. Open: the mt6878 M4U register layout (bank bases, PT base format, who programs it: kernel or
  TF-A through `MTK_SIP_IOMMU_CONTROL`). Downstream has only `iommu_debug.c` port tables for mt6878, not the core.
- **First frame (seen):** the M4U is shadowed by the hypervisor ("hyp-mmu type2", SMC 0xbb00ffa4 returns 1). The
  write to +0x0 is trapped (reads back 0x7b900000, the shadow), and mappings only take effect after SMC
  `HYP_PMM_HYPMMU_TYPE2_INV` 0xbb00ffa7 (sa, ea in `MTK_IOMMU_TLB_ADDR` form, tab_id 0 = MM). `IOVA_TO_PHYS` 0xbb00ffa6
  then gives 0x42580608 for IOVA 0x42580000. With `m4u=3` (now default) all 384000 bytes are written, no SMPU
  violation: 640x480 packed RAW10, 8 Bayer color bars (TM pattern 0xc). On MT6878 camera traffic is always
  translated (downstream sets `SKIP_CFG_PORT`; larb MMU_EN is not the switch). Before the fix, faults went to
  IVRP 0x114 = 0xc0000007 (PA 0x7_c000_0000), which is what the SMPU flagged. Source: `drivers/iommu/mtk_iommu.c` in
  NothingOSS/android_kernel_device_modules_6.1_nothing_mt6878 (`mt6878_data_disp`).
- Next: the real GC16B3C path (CSI D-PHY on SENINF_1, sensor init over i2c4), then a V4L2 driver with a proper
  IOMMU domain instead of the hand-made table.
- Older guesses (before the above): TM needs a pixel mode other than 1 or the vendor's DFS step; or the TM output is only valid
  in stagger/VC mode with a matching cammux VC filter. Next: compare with the real sensor path (GC16B3C streaming
  through the CSI PHY), which the vendor code also drives.
- Never devmem camsys while cam-main is off (bus hang, watchdog reboot). Modules cannot be unloaded (no rmmod in this
  kernel); reboot with `echo b > /proc/sysrq-trigger` between tries.

### 2026-12-13: towards Denial (`tetris-0002`/`0003`)

- Rescue shell on `/dev/ttyACM0` works (host: `setfacl -m u:tay:rw /dev/ttyACM0`). `uname`: `7.2.0-cmf-wifi-pmic+`,
  MemTotal 7222196 kB, `cmf,lk-memory` = `lk`, `cmf,lk-modem-diagnostic` = `modem-reservations-differ` (the reference
  phone has an Android 16 bootloader, ours is from the Android 14 firmware). No SD card.
- Root goes on the whole `userdata` partition (user decision, no SD). The stock initramfs cannot do that, so we build
  the kernel ourselves. Init change: ECM network next to the ACM console (phonewave's MAC scheme), then the first
  `userdata` that holds `/usr/lib/phonewave-system/root` is mounted read-only and systemd started, with the device's
  units from `devices/tetris/boot/tail/` copied to `/run/systemd/system` (phonewave's tail layout).
- `tetris-0002` was started before the tail change; superseded by `0003`, never flashed.
- Phonewave `image/build --published` wrote `userdata.img` (2.3 GB sparse), then failed building the shared
  `init_boot` (needs the maintainer's vault busybox/dropbear); we don't use that. Flashed to `userdata` (LK fastboot,
  `max-download-size` 128 MiB, 19 chunks, 67 s).
- `tetris-0003` (sha256 `114e2e6b…`): kernel 14 MB, module erofs tail 12 MB at 14000128, erofs built in. Booted the
  Phonewave root: host got `10.77.71.1` over ECM, SSH answers, root console on `ttyGS0`. `denial.service` crashed
  (SIGABRT) on `DRM_IOCTL_MODE_CREATE_DUMB failed: Cannot allocate memory`: no CMA, and the OVL's `native-scanout`
  pool is 64 MiB (~5 buffers of 1080x2400).
- `tetris-0004` (sha256 `43b5e99c…`): `native-scanout` 256 MiB (`0002-dts-larger-scanout-pool.patch`). Denial
  stays `active`, 0 restarts; modules mounted from `boot_a`. GLES 3.2 context fails, falls back to 3.0. Failed unit:
  `slot-success` (phonewave's A/B marker). Screen not yet confirmed.
- Reboot to fastboot works from Linux: `systemctl reboot --reboot-argument=bootloader`.
- After `tetris-0004` the user saw Denial on screen, logged in; touch works. Settings said "No battery" while the
  status bar showed the right percent: Settings counts a battery only with UPower `EnergyFull > 0`, and UPower 1.91
  derives energy only from `charge_full`, which the driver lacked.
- `tetris-0005` (sha256 `210e1e75…`): kernel patch `devices/tetris/kernel/0020` reports `charge_full`. UPower now
  shows 16.5 Wh full; the user confirmed Settings shows the battery. Camera does not work yet (user).
- eSIM: the phone has none (Nothing support page); physical SIM only.
- `tetris-0006` (sha256 `3ca72a67…`): Wi-Fi/BT vendor modules (`tools/build-connectivity.sh`: Nothing's
  `android_kernel_modules_nothing_mt6878` and `…device_modules_6.1…` branch `mt6878/Tetris/16b`, connectivity
  fingerprint matches cmf-mainline's `1c5d154b…`, its three patches) in the module tail with the phone's firmware.
  `cmf-wifi-calibrate.service`: NVRAM accepted, BT and Wi-Fi calibration ret 0, `wlan0` up in 5 s. NetworkManager
  scans 20 networks, 2.4 and 5 GHz. The user connected to their network from Denial's Settings. Not yet: Bluetooth (no HCI device; needs
  cmf-mainline's `cmf-bluetooth` bridge). `mtk_connfem` probe returns -95, same as cmf-mainline's unbound FEM.
- `tetris-0007` (sha256 `128fa1d1…`): `cmf-bluetooth.service` in the tail runs cmf-mainline's H4 bridge
  (`/dev/stpbt` to `hci_vhci`) and then starts BlueZ. `hci0` powered at boot, scan finds 17 devices; the user saw
  Bluetooth work. Address is `00:00:46:67:61:01`, a placeholder from the vendor driver (phonewave's `radio-addr`
  could derive a real one). Pairing and audio not tested.
- `tetris-0008` (sha256 `1c87e38b…`): `CONFIG_SECURITY_LANDLOCK=y`. pacman 7 refused to sync without it
  ("Landlock is not supported by the kernel"); now `pacman -Syu firefox` works (Firefox 162 installed). The image
  has no browser; `mobile-config-firefox` is not in the repos.
- Sound: the card (`CMF_Phone_1`) probes, but there is no UCM, so PipeWire offers only Pro Audio and it was off, and the
  mixer paths were unset. `devices/tetris/rootfs/` (installed with `tools/install-rootfs.sh`, phonewave's layout) adds a
  WirePlumber rule for `pro-audio` and cmf-mainline's `cmf-audio-mixer` at boot. After a reboot the profile is
  active and the speaker sink is default; playback opens without error. Not yet heard by the user.
- Speaker **stutters** (user: about 1 s of sound, then broken up). Not PipeWire: the same through `aplay -D hw:0,0`
  with PipeWire stopped, in S16_LE and S32_LE. DMA is fine (5 s played in 5.04 s, `Afe_ISR` 47/s, no xrun). The
  AW88261's SYSST (reg 0x01, regmap debugfs `6-0034`) reads `0x0311` (PLL locked, clock present, switching) when it
  plays, then `0x0021` (**NOCLKS**): the I2S clock to the amp stops. It happens at a random point, 0.5 to 3 s in, and
  sometimes not at all; same with Wi-Fi and BT radios off and with cpuidle `state1` disabled. ASoC DAPM shows
  `APLL2`, `I2SOUT4`, `Speaker` on throughout; no runtime-PM change of audio devices. (APLL2 for 48 kHz is the
  driver's documented choice.) No newer audio fix in cmf-mainline. Guess, not verified: something outside the audio
  driver gates APLL2 or the ETDM out clock. **Do not read `/sys/kernel/debug/clk/clk_summary`**: it
  hung the SoC and the watchdog reset the phone (13:31).
- Speaker **works** (user heard it clean in Amberol). The stutter depends on the rate: with `aplay -D hw:0,0`,
  48 kHz lost the amp clock in about 2 of 3 plays, 44.1 kHz in 0 of 11. Read through `/dev/mem`
  (`busybox devmem`), the hardware stays constant while the amp reports NOCLKS: `AUDIO_TOP_CON4` 0x2614,
  `AUDIO_ENGEN_CON0` 0x9, ETDM_IN4/OUT4 CON0 0x109ff801 (32-bit slots, 64 fs), cowork 0x88b2a008, APLL2 PCW 0x78fd5264.
  The APLL2 tuner only toggles the PCW's last bit; with the tuner off (0x11050038 = 0x374) the clock still drops.
  Tuner and mux settings equal Nothing's downstream driver. The amp's I2SCTRL follows the rate (0x34e8 at 48 kHz,
  0x34e7 at 44.1 kHz). Root cause still unknown. Workaround: `51-tetris-audio.conf` pins the card to 44.1 kHz
  (`audio.rate`, `audio.allowed-rates`) and PipeWire resamples; the earlier tsched/period settings are removed,
  because they did not help. The regmap debugfs of the AFE shows the register cache (REGCACHE_FLAT), not the hardware.
- **Camera, first step:** cmf-mainline's camera kernel patches are not published (their status page, 2026-12-11),
  and the MT6878 kernel tree has no camera drivers. Stock DT (`vault/phone/lk.dtb`): front GC16B3C on `i2c4`
  (0x11c23000) at 0x10, EEPROM 0x50; DOVDD = fixed regulator on GPIO23, AVDD GPIO19, DVDD GPIO20, reset GPIO24,
  MCLK on pin 96 function 1 from `camtg5_sel` (parent `uvpll192m_d8`, 24 MHz). Rear IMX882 and SC202CS are also in the
  stock DT. With `devices/tetris/camera/cmf_cam_mclk.ko` (MCLK on) and `front-sensor-id.sh`, the sensor answered:
  chip ID **0x16b3** (observed). Downstream sources: Nothing's `android_kernel_modules_nothing_mt6878`,
  `mtkcam/imgsensor/src-v4l2/common/gc16b3c_mipi_raw` (sensor) and `mtkcam/camsys/isp7sp` (seninf, CAMSV; MT6878
  uses `isp7sp`). Still missing: camera power domains, camsys clocks, seninf/CSI PHY, CAMSV DMA, IOMMU, a V4L2
  sensor driver. Denial's camera service (phonewave `braun`) expects a Qualcomm camss graph. This kernel has no
  module unloading: the MCLK test stays on until reboot.
- **Sensors:** `cmf-scp-sensors` failed with "Sensor enumeration failed": this phone's SCP lists `sip3510_als`, not
  `ltr569_als` (also `icm4n607_acc`/`_gyro`, `af6133e` magnetometer, `sip3510_ps` proximity, SAR). Patch 0021 accepts
  it.
- `tetris-0009` (sha256 `73959fe8…`): patch 0021. Accelerometer and light sensor probe ("SCP accelerometer and
  ambient-light sensor available"); light reads 17-57 lux indoors (not checked against a meter; IIO name still says
  `ltr569`). Rotation was wrong in every direction: Denial takes rotation from `steinerd` (IIO backend), not
  `iio-sensor-proxy`, and steinerd applies the kernel's `in_accel_mount_matrix` (-1, -1, 1), which udev's
  `ACCEL_MOUNT_MATRIX` cannot override. The raw axes already match steinerd's frame (upright y = +g, right edge up
  x = +g, flat z = +g). `steinerd/top` = `-y` in the tail turns it back; tried live through an overlay on
  `/usr/lib/modules/<release>`, and the user confirmed upright and both sideways orientations right.
- `tetris-0010` (sha256 `258d762e…`): the device tail (`devices/tetris/boot/tail`) is now also copied into the module
  erofs's release folder, phonewave's layout, so `steinerd/top` is there. Flashed and booted: steinerd reads `-y` from the erofs (no overlay), axes right.
- `tetris-0011` (sha256 `9b246138…`): patch 0022, first version: the SCP's `sip3510_ps` (type 8) enabled and logged.
  Records: word 0 = distance the SCP decided (0 near, 5 far), word 1 = raw count (about 2400 uncovered, 3160-3360
  covered by a hand). Seen over three covers.
- `tetris-0012` (sha256 `52c39897…`): patch 0022, final: `in_proximity_raw` = 1 when the SCP says near,
  `in_proximity_nearlevel` = 1. steinerd picks it up (`iio proximity: cmf-scp-sip3510-ps near>=1`);
  `steinerctl watch proximity` showed Near true/false for both of the user's two covers. Not tried in a call
  (no SIM). Note: `busctl call ... Claim` drops the claim when busctl exits; use `steinerctl watch` to test.
- Automatic brightness (Settings, Display) works on `tetris-0012`: Denial claims steinerd's light sensor and sets the
  backlight (the user saw it change; 1177 lux gave 1065/2047). The light sensor reads up to about 1200 lux under a
  lamp, 4-14 lux indoors.
- `tetris-0013` (sha256 `cd83e8ce…`): camera step 1, power. Kernel patch 0023 adds a camera power controller
  (`mediatek,mt6878-camera-power-controller`: csi-rx 0xe9c, cam-vcore 0xe5c, cam-main 0xe48 below cam-vcore; offsets
  and bus-protection bits from downstream `drivers/soc/mediatek/mtk-scpsys-mt6878.c`). Its top domains are linked
  below mm-infra from the display controller, named by `power-domains`; the display controller's own code paths
  stay untouched. DT in `devices/tetris/cmf-mainline/0003`, with a test node at 0x1a000000. Seen: all three off at
  boot; `devices/tetris/camera/cmf_cam_power.ko` bound = cam-vcore and cam-main on (PWR_CON 0xc200000d), camsys
  CG_CON at 0x1a000000 reads 0x0fffffff (all gates closed); unbind = back to 0x02000012/0x02001112; second cycle
  clean, display unaffected. Not tried: csi-rx, the ISP domains, cam-suba/subb, CCU.
- `tetris-0014` (sha256 `ff1621bc…`): camera step 2, clocks. Kernel patch 0024 adds `clk-mt6878-cam.c` (built in):
  `mediatek,mt6878-camsys-main` at 0x1a000000 (20 gates, two banks) in cam-main and `mediatek,mt6878-cam-vcore`
  at 0x1b204000 (the two DCM-disable gates, bit 1 = SMI APB) in cam-vcore, both with runtime PM. The test node
  now takes cam, seninf, camsv, cam2mm0, camsv-con and smi-apb. Seen: domains off at boot; test module bound =
  both domains on, CG0 0x0ffef3ef (bits 4, 10, 11, 16 open), CG1 0x1f (bit 5 open), vcore 0x2c = 0x2, rate 624 MHz;
  unbind = domains off, PWR_CON back to boot values. Display unaffected.
- Camera plan (survey, 2026-12-13; facts from the stock DT `vault/phone/lk.dtb` and downstream sources):
  - Target: braun (Denial's camera service) already has a MediaTek route (`Pipeline::MtkSeninf`): a media graph whose
    driver is `mtk-seninf`, sensor -> seninf subdev -> camsv subdev -> video node, 16-bit Bayer, standard sensor
    controls (exposure, analogue gain, hblank, pixel rate, orientation, rotation). It was written for linux-perpetua's
    `drivers/media/platform/mediatek/isp6s` (MT6877, OnePlus ivan, working since 2026-12-06). MT6878 is isp7sp, a
    different register layout, so only the shape carries over.
  - Front GC16B3C (i2c4 0x10) is on `seninf-csi-port-0`, 4-lane D-PHY, RAW10 RGGB, MCLK 24 MHz. Mode 2304x1296
    (`gc16b3_2304x1296_30fps_addr_data`): pclk 612 MHz, line 5508, frame 3664, pixel rate 280.32 Mpix/s (701 Mbit/s
    per lane). Exposure 0x0202/3, frame length 0x0340/1, gain 0x0204/5 (0x400 = 1x, max 16x), stream 0x0100
    (0x01 on, 0x80 off). Pedestal 64.
  - SENINF (`mtk-csi-phy-3-1`, iomem mt6878): if base 0x1a00e000 (0x18000), ana 0x11c80000 (0x30000); IRQ SPI 152.
    Port 0 4-lane = SENINF_1. Domains csi-rx + cam-main. Downstream `mtk_csi_phy_3_1/mtk_cam-seninf-hw_phy_3_1.c`
    compiles unchanged against this kernel as a module (8 small missing symbols); its headers are plain #defines.
  - CAMSV1 (camsv-id 0, cammux 0): base 0x1a100000, DMA 0x1a110000, SCQ 0x1a120000, inner +0x8000; IRQs SPI
    651-653, 669; larb14 port 1 (imgo); clocks cam, larb14, camsv_top, cam2mm0/1 gals, camsv_a. Image DMA per tag:
    WDMA_BASE_ADDR_IMG1 0x200 (+0x40 per tag), MSB 0x204, BASIC 0x210.
  - No IOMMU node in our DT: the display already DMAs untranslated, so camera larb ports should too (to verify).
  - Kernel has no media support yet; boot_a is 64 MiB with ~1.6 MiB free. The module tail erofs is uncompressed
    (32.9 MiB); the kernel has LZ4/zstd erofs, so compressing it frees the room. (A first 0010 build
  copied into two folders, came out 1.3 MiB too big for `boot_a` and was discarded unflashed.)
- `cmf-wlan-quiet.service` (from cmf-mainline) added to `devices/tetris/rootfs`: the gen4m driver logs much less.
- Boot time: Denial starts 3.5 s into userspace; `graphical.target` at 20 s, because Wi-Fi bring-up waits until 15 s.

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


### 2026-12-15: sound modes and volumes per kind of sound

- A volume key shows two buttons left of Denial's capsule: the sound mode (tap cycles Sound, Vibrate, Silent) and "…",
  which opens sliders for Notifications, Ringtone, Alarm and Calls (16 dots, orange accent). Media stays on Denial's
  capsule. Settings: `tetris_sound.mode`, `tetris_vol.notification|ring|alarm|call` (plugin keys).
- Our notification and charging sounds follow the mode: Sound plays them at the Notifications volume (`pw-play --volume`),
  Vibrate buzzes twice, Silent does nothing.
- Android (Droidloom) follows too: tetris-reply.service now also takes `{"ringer": ...}` and `{"volume": [stream, share]}`
  and runs `cmd audio set-ringer-mode` / `set-volume` (streams 5, 2, 4, 0).
- Seen on the phone: buttons and sheet show; tapping Notifications at 59 % saved 59 and set Android stream 5 to 4 of 7;
  the mode button set Android to VIBRATE (stream 5 to 0) and back to NORMAL (4 again).
- Not seen/heard: sounds at a lower volume (main volume is 0), the double buzz in Vibrate mode.
- Limit (guess, not measured): our per-kind volume is on top of the main volume, since all our sounds share one
  PipeWire sink. Ringtone, Alarm and Calls sliders only affect Android so far; calls-manager and a future alarm app
  should read `tetris_vol.*`.

### 2026-12-15: alarms, alarm sounds, two shell freezes on a screen turn (no new image)

- Clock alarms: `tetris-clock.service` (root, `devices/tetris/clock/tetris-clock-helper.py`) reads
  `~tay/.config/tetris-clock/alarms.json`, arms the next alarm on a `CLOCK_REALTIME_ALARM` timerfd, and when it fires holds
  a sleep inhibitor, wakes the screen, vibrates and loops the sound at the Alarm volume (it raises the speaker itself and
  puts it back after). `ringing.json` in `/run/user/1000/tetris-clock` makes the shell show a full-screen ring with
  Snooze and Stop. Sounds: dots, rise, bells, classic, gentle, and the tunes sunrise, groove, chip (about 30 s each);
  `own:FILE` plays a file from `~/Music/Alarms`.
- Seen on the phone: test rings start, show the overlay, Stop ends them; speaker 0.90 while ringing and 0.10 after;
  groove plays through the ring path. Not seen: an alarm waking the phone from real suspend. The Clock app (GPUI, to
  edit alarms) is not written yet: `devices/tetris/clock/app/` holds only its Cargo.toml and desktop entry.
- Freeze 1, Camera turn: "output rotation did not finish ... elapsed=2.88s", then no frames. A new turn started while the
  previous one was still animating. `denial-cmf` patch 0004 makes a turn wait (CI run 49566222958, denial 0.7.3-1.12).
- Freeze 2, same steps after 0004: deniald's `io.flutter.ui` thread at 100 % CPU. gdb plus a symbolised rebuild of the
  same libapp.so (gen_snapshot `--save-debugging-info`, byte-identical) put it in `HomeGridLayout.reflowSlots`: in
  landscape home has two rows and the bottom row takes single rows only, so a home widget two rows tall fits no cell and
  the search never ended. Patch 0005 shrinks such an item, or leaves it out of that layout (CI run 49569865991).
  Its new unit test was not run here (no Flutter on the PC). Installed as denial 0.7.3-1.13 and Denial restarted
  (user OK); a Camera turn under it is not tested yet.
- Clock app (`devices/tetris/clock/app`, GPUI, built in denial-apps' Settings workspace by `tools/install-clock.sh`):
  tabs Alarms (list with switches, editor for time, days, sound, Try it, Delete; snooze length), World (local time and
  cities from a list of 20, jiff with the system tzdata), Timer (presets, steps, sound; the helper rings it, so it
  ends on time with the app closed: `{"timer": S}`, `{"timer_cancel": true}`, `timer.json`) and Stopwatch (laps).
  Seen on the phone: every tab draws; an alarm edited by taps saved 06:05 Mon+Fri Groove and the helper planned it;
  stopwatch laps; a 5 s helper timer rang as "Timer" and cleared `timer.json`. Not seen: the in-app Timer Start button
  end to end, the launcher icon (`org.denialwm.Clock.png`, 512 px, hicolor).
- Screenshot feedback (`TetrisScreenshot` in tetris_lock.dart, in place of Denial's flash in denial_shell.dart; setting
  `tetris_style.screenshot`: shrink, dots, flash, off). deniald sends `screenshotCaptured` once the pixels are
  copied, but the PNG in ~/Pictures/Screenshots is complete only about 2.4 s later (measured: size 0 until then), so
  the thumbnail shows a pulsing dot grid until the file's size holds still. Tests trigger the chord with
  `devices/tetris/tests/shotkey.py` (uinput Power + Volume Down). Seen: thumbnail, picture, preview, Delete
  removing the file. Not seen: the Dots wave, swipe to dismiss.
- Gallery (CMF), `tetris-gallery`, GPUI like Clock, built in the Settings workspace by `tools/install-gallery.sh`
  (self-test on the phone: raster edit, PNG round trip, thumbnail cache). Thumbnails are cached as JPEG in
  ~/.cache/tetris-gallery; Delete moves to ~/.local/share/Trash with a .trashinfo. The editor paints the edit live with
  GPUI paths; `paint.rs` burns the same shapes into the file on save (antialiased strokes, one coverage per shape, so a
  marker does not darken where it crosses itself). Touch: a canvas claims GPUI's TouchDragEvent like Settings' colour
  pad. The shell starts it with `launchApplication(['tetris-gallery', '--edit', path])` (deniald's own environment
  has no WAYLAND_DISPLAY, so `Process.start` would not reach the compositor). Seen on the phone: everything in
  ROADMAP Phase 7 item 9. Not seen: the launcher icon, Camera album with real photos, very large pictures.
- Gallery labels: `denial_look_gpui::input::TextInput` (its IME handler turns on text-input-v3, so Denial's keyboard
  types into it), painted live with GPUI's `shape_line`, burnt in by cosmic-text 0.19 (already in the lock through
  GPUI) in the app's own font family, bold. Focus alone does not raise the keyboard; a tap on the field does.
- Keyboard covering apps: Denial lifts the window or lets apps follow `denial_keyboard_inset_v1`; with neither the
  Gallery stayed under the keys. `osk.resizeApps` was false in ~/.config/denial/settings.json. Set to true, deniald
  resizes the foreground app above the keyboard (seen with the Gallery). Other apps not checked one by one.

## Test images

| Image | Date | Kernel / source | Flashed to | Result |
|---|---|---|---|---|
| `tetris-0035` | 2026-12-14 | cmf-mainline + `0001`–`0027` | `boot_a` | boots; `/dev/fp_illumination` answers, HBM light not measured |
| `tetris-0036` | 2026-12-14 | as 0035; `goodix_fp` binds as `tee-fp`, node also `goodix,g3s` | `boot_a` | boots; libfprint's `uff` driver finds the sensor |
| `tetris-0037` | 2026-12-14 | as 0036; boot tail with `fingerprint/sensor.conf` (`Worker=cmf-fp`) and `denial/fingerprint.json` | `boot_a` | boots; a finger enrolled from Denial Settings (user, "buggy and slow but works") |
| `tetris-0038` | 2026-12-14 | as 0037; `denial/fingerprint.json` with a 270 px target | `boot_a` | boots; finger unlock works with the 270 px target (user: "better, still a little slow, but good enough") |
| `tetris-0039` | 2026-12-14 | as 0038; `BT_RFCOMM`, `BT_BNEP` | `boot_a` | boots; HFP offered, buds' microphone silent over HFP |
| `tetris-0040` | 2026-12-14 | as 0039; BTCVSD node and card link, `SND_SOC_MTK_BTCVSD` | `boot_a` | boots, **no sound card** (btcvsd `request_irq` -EINVAL); replaced by 0039 again |
| `tetris-0041` | 2026-12-14 | as 0040; btcvsd IRQ trigger from the DT | `boot_a` | boots; card with PCM 6 `BTCVSD`; mSBC from the buds decoded by cmf-btsco |
| `tetris-0042` | 2026-12-14 | as 0041; camera RGGB, DW9800W lens subdev | `boot_a` | boots; rear photo colour right, braun autofocus sharp |
| `tetris-0043` | 2026-12-14 | as 0042; lens range from the EEPROM, lens parked at stream off | `boot_a` | boots; range not read (stubbed `v4l2_ctrl_find`) |
| `tetris-0044` | 2026-12-14 | as 0043; focus control kept by pointer | `boot_a` | boots; calibration 419/758 read, lens 319..858, AF sharp |
| `tetris-0045` | 2026-12-14 | as 0044; `0030` battery temperature and JEITA, `0031` tphy role switch work | `boot_a` | boots; 30 C, follows load; charger limits kept by the driver; no USB PHY WARNING |
| `tetris-0046` | 2026-12-14 | as 0045; `0032` MT6685 RTC alarm, DT `0010` RTC interrupt, `mtk_pm_domains.disp_system_sleep=1` | `boot_a` | boots; s2idle woken by the RTC once 0x528 was set by hand |
| `tetris-0047` | 2026-12-14 | as 0046; RTC interrupt enable in the driver, `0033` no sleep on a charger | none | built, not flashed: changed before the flash (0048) |
| `tetris-0048` | 2026-12-14 | as 0047; `0033` refuses with -EBUSY | `boot_a` | boots; 0x528 set by the driver, alarm interrupt fires, sleep refused on the charger |
| `tetris-0049` | 2026-12-14 | as 0048; cmf-mainline `0011` Kinibi command wait freezable | `boot_a` | boots; logind suspend woken by the RTC, also with a fingerprint verify waiting |
| `tetris-0050` | 2026-12-14 | as 0049; `0034` battery driver bound to `mt6375@34`, charger events wake; DT `0012` | `boot_a` | boots; **no battery driver** (wake IRQ set twice, -EEXIST) |
| `tetris-0051` | 2026-12-14 | as 0050; wake IRQ left to the I2C core | `boot_a` | boots; battery driver bound, charger interrupt armed for wakeup |
| `tetris-0052` | 2026-12-14 | as 0051; `0035` mtu3 sleeps with the bus suspended | `boot_a` | boots; Denial's suspend on battery taken (woken by Wi-Fi after 20 ms) |
| `tetris-0053` | 2026-12-14 | as 0052; `0036` RTC clears PWREN at power-off | `boot_a` | boots; sleep on battery, wakes by Power, RTC and charger; power-off stays off |
| `tetris-0054` | 2026-12-14 | as 0053; no root autologin on `ttyGS0` | `boot_a` | boots; `systemctl reboot` shuts down in 2.5 s (was 1 min 47 s) |
| `tetris-0055` | 2026-12-16 | as 0054; hci_vhci keeps Bluetooth links through system sleep (patch 0037) | `boot_a` | boots, all services up; Bluetooth links through sleep not tested yet (no earbuds connected, no sleep seen) |
| `tetris-0056` | 2026-12-16 | as 0055; modem reservations as our Android 14 LK sets them (cmf-mainline patch 0013) | `boot_a` | boots; modem node okay, modem reaches "ready" with tetris-modem, AT port answers, signal measured |
| `tetris-0057` | 2026-12-16 | Track B: our 43 kernel commits on linux-perpetua `perpetua-v7.3` (Linux 7.3.7), `devices/tetris/perpetua/patches` | `boot_a` | boots; Denial, GPU, Wi-Fi, BT, modem, audio, sensors, TEE up; sleep on battery not tested |
| `tetris-0058` | 2026-12-16 | Track B kernel as `0057`, built-in initramfs is Phonewave's `image/init-boot --ramdisk` (`PHONEWAVE_RAMDISK`) | `boot_a` | boots; Phonewave's init mounts the tail from `boot_a`, roots `userdata`; same as `0057` otherwise |
| `tetris-0059` | 2026-12-17 | as `0058` plus the panel's 60 Hz mode (perpetua patch 0046) | `boot_a` | boots; both modes offered, Denial switches 60/120 at run time (vblanks 59.6 / 119.2 Hz) |
| `tetris-0060` | 2026-12-17 | as `0059` plus charge limit and bypass charging on `cmf-battery` (perpetua patch 0047) | `boot_a` | boots; thresholds and `inhibit-charge` switch the charge enable, through sysfs, UPower and deniald; `tetris-sleeptest` not started (ordering cycle) |
| `tetris-0061` | 2026-12-18 | as `0060` plus always-on display switch `ambient` in the s6e8fc3x02 driver (perpetua patch 0048, stock AOD writes) | `boot_a` | boots; deniald blanks into AOD (switch Y, backlight 120), minute refreshes and wake without DSI errors; panel picture not seen |
| `tetris-0062` | 2026-12-18 | as `0061` plus `denial/ambient-display.json` in the boot tail | `boot_a` | boots; profile copied to `/etc/denial` by tmpfiles; AOD cycle as 0061; user saw bars, not a clock (video mode); replaced by 0061 |
| `tetris-0063` | 2026-12-19 | as `0062` plus `clusteroff` idle state on every CPU (cmf-mainline dts patch 0014) | `boot_a` | boots; `clusteroff-l`/`-b` used; AOD profile came back with the tail; replaced by 0064 |
| `tetris-0064` | 2026-12-19 | as `0063` without `denial/ambient-display.json` in the boot tail | `boot_a` | boots, `running` in 2 min; no AOD; asleep 65 mA with GNSS idle (see log) |
| `tetris-0065` | 2026-12-20 | as `0064` plus `mcusysoff` idle state on every CPU (cmf-mainline dts patch 0015) | `boot_a` | boots; `mcusysoff` used; asleep 60 mA |
| `tetris-0066` | 2026-12-20 | as `0065` plus `s2idle` PSCI state (dts patch 0016, dropped) | `boot_a` | boots; asleep 147 mA, s2idle state left at once; replaced by 0065 |
| `tetris-0069` | 2026-12-28 | Linux 7.4 (`tetris/v7.4-wip`); MT6685 on upstream `mtk-spmi-pmic` + `rtc-mt6685` (dts 0016) | `boot_a` | boots, all checked features up; RTC alarm interrupt never fires |
| `tetris-0070` | 2026-12-28 | as 0069; upstream PMIF RCS dispatch; MT6363 on upstream core, keys, regulators (dts 0017) | `boot_a` | boots; RTC alarm fires; modem, Wi-Fi, Bluetooth, Power key up |
| `tetris-0071` | 2026-12-28 | as 0070; modem rails on upstream `mt6363-regulator`, `cmf-md-resources` without regulators | `boot_a` | boots; modem connected |
| `tetris-0072` | 2026-12-28 | as 0071; MT6375 on upstream MFD and charger, our gauge as its child | `boot_a` | boots; charger cycles about 5 times a second (termination on) |
| `tetris-0073` | 2026-12-28 | as 0072; gauge turns charge termination off | `boot_a` | boots; charges steadily over USB, bypass and sleep refusal work |
| `tetris-0074` | 2026-12-28 | as 0073; our MT6363 keys, MT6363 RF regulators and consys audio regmap dropped | `boot_a` | boots; modem connected, charging |
| `tetris-0075` | 2026-12-29 | clean series `tetris/clean` (perpetua v7.4 + minimal tetris), no shim | `boot_a` | no SSH/USB, looked stuck; fastboot back to 0074 |
| `tetris-0076` | 2026-12-29 | 0075 + USB as device + LK's ramoops words | `boot_a` | boots, USB/SSH, pstore; black screen (simplefb ioremap) |
| `tetris-0077` | 2026-12-29 | 0076 + splash buffer no-map + tphy work fix | `boot_a` | boots, USB/SSH, `/dev/fb0`, no kernel warnings |
