<p align="center"><img src="docs/media/charts/banner.svg" alt="cmf-denial: Denial on the Nothing CMF Phone 1" width="100%"></p>

**[Denial](https://github.com/denialwm) on the Nothing CMF Phone 1** (`tetris`, A015, MediaTek Dimensity 7300 / MT6878,
Mali-G615 MC2). Linux 7.3 ([linux-perpetua](https://github.com/denialwm/linux-perpetua) with our patches), Arch Linux ARM,
Denial as the phone's shell. Android apps run in a container on
top; Android itself does not boot.

<p align="center"><img src="docs/media/charts/hero.svg" alt="84 % of the phone works under Denial: 5 days, 200 commits, 59 kernel test images, 46 kernel and DT patches" width="920"></p>

<p align="center">
<img src="docs/media/screens/home.jpg" width="19%" alt="Home screen with the dot-matrix clock">
<img src="docs/media/screens/drawer.jpg" width="19%" alt="App drawer with the edge light">
<img src="docs/media/screens/quick-settings.jpg" width="19%" alt="Quick settings">
<img src="docs/media/screens/style.jpg" width="19%" alt="Settings: wallpaper and style">
<img src="docs/media/screens/about.jpg" width="19%" alt="About phone: Linux 7.2 on the CMF Phone 1">
</p>
<p align="center"><sub>Screenshots taken on the phone (grim), 2026-12-16. City, network name, MAC addresses and some app names are blurred.</sub></p>

### Demo videos

[![Destroy it All: Denial on CMF Phone 1](docs/media/destroy-poster.jpg)](https://github.com/taynotfound/cmf-denial/releases/tag/demo-edits)

**Watch:** [Destroy it All, 16:9](https://github.com/taynotfound/cmf-denial/releases/download/demo-edits/destroy_16x9.mp4) ·
[9:16](https://github.com/taynotfound/cmf-denial/releases/download/demo-edits/destroy_9x16.mp4) ·
[Phantom, 16:9](https://github.com/taynotfound/cmf-denial/releases/download/demo-edits/phantom_16x9_v2.mp4) ·
[9:16](https://github.com/taynotfound/cmf-denial/releases/download/demo-edits/phantom_9x16_v2.mp4).
Every phone shot in them is a real screen recording from the phone ([how they were made](demo-edit/)).

| | |
|---|---|
| ![The unlock on the drop](docs/media/destroy-drop.jpg) | ![A notification and the edge light](docs/media/destroy-notify.jpg) |

## What this adds to Denial

This is an add-on to Denial, not a fork that competes with it. Denial's shell, Settings and apps run as upstream
ships them; everything below sits next to them. Every style we add has its own switch in Settings, and each one can
go back to Denial's stock look.

**Hardware Denial does not cover yet.** The kernel patches for the MT6878 (display, GPU power, modem, audio, PMIC,
charger, sensors) and the system pieces this phone needs: `tetris-modem` (starts the MediaTek modem), `t2-speechd`
(call audio through the modem's speech DSP), `cmf-bluetooth`, `braun` (camera), `cmf-mnld` (GPS), the fingerprint
reader, `cmf-vnc` and `tetris-watch`.

**`org.dmail` for MediaTek.** Phonewave's `dmail` has no MediaTek modem support, so `tetris-dmail` serves the same
D-Bus API from ModemManager, NetworkManager and the GPS engine: Location1, Voice1 (calls), Messages1 (SMS),
Modem1 and Data1. Denial's own Calls and Messages apps, the mobile icon and Settings → Mobile network work through it
unchanged. `tetris-callaudio` serves `org.callaudio` so the call screen's speaker and mute buttons reach the modem.

**The CMF look, as options.** Settings pages added through a shell plugin, each with its own switches:

| Page | What it changes |
|---|---|
| Lock screen (CMF) | Dot-matrix lock clock, unlock seam, depth effect |
| Home clock (CMF) | The dot clock on the home screen |
| Style (CMF) | Orange or wallpaper accent, launch animation, edge light, dot icons; Calls, Messages and Contacts in the CMF look (dot type, unread dots, avatars mono, accent or colour) |
| Power (CMF) | Low power mode: CPU and GPU caps, 60 Hz panel, on at a battery level of your choice |
| Gestures (CMF) | Face down for Do Not Disturb, chop twice for the torch |
| Sound (CMF) | Silent (Do Not Disturb) stops all vibration: touches, keys, notifications and calls |
| Privacy (CMF) | Switches that turn the driver off, not just the permission (see below) |
| Hotspot (CMF) | Wi-Fi hotspot beside the phone's own Wi-Fi (Denial's Hotspot row has no backend yet): name, password, 2.4 or 5 GHz, devices connected; quick tile |

**Privacy switches that switch off hardware.** `tetris-privacy` does more than a software permission: camera off
unbinds the camera drivers, microphone off cuts the codec's input paths and locks them, location off removes the
GNSS device nodes, cellular off stops the modem, Wi-Fi and Bluetooth off power the chips down. The state is kept
across restarts. Camera, Microphone and Location have quick tiles.

<p align="center">
<img src="docs/media/screens/privacy.jpg" width="30%" alt="Settings: Privacy (CMF), one switch per driver class with what off means">
<img src="docs/media/screens/mobile.jpg" width="30%" alt="Settings: Mobile network served by tetris-dmail; carrier, APN and addresses blurred">
</p>
<p align="center"><sub>Taken on the phone, 2026-12-17. Carrier, APN and addresses are blurred.</sub></p>

**Apps of our own.** Contacts (save numbers from Calls), Clock, Weather, Calculator, Notes, Recorder, Gallery,
Sensors, Camera with QR codes, and the Assistant (Claude Code with a voice sheet).

**Patches to Denial itself** ([`denial-cmf/`](denial-cmf)), rebuilt daily from upstream's release and offered
upstream (the first, settings saved after an outside edit, is in Denial since 0.7.4): output rebuilds while Flutter is busy, a switch to keep new apps
in the drawer, a launcher reflow fix, and a quiet return to sleep after a wake nobody asked for.

## Status

**84 % under Denial** (`tetris-0059`, 2026-12-17). The phone works as a daily driver, mobile data, calls and SMS
included; call audio in a real call is not confirmed yet. Only what was seen working on the phone counts; [ROADMAP-cmf.md](ROADMAP-cmf.md) has the score per area and
[PORTING-cmf.md](PORTING-cmf.md) the full log.

<p align="center"><img src="docs/media/charts/score.svg" alt="Score per area, from ROADMAP-cmf.md" width="920"></p>

| Works | Partly | Not yet |
|---|---|---|
| Boot (LK → shim → 7.3 on `boot_a`, dual boot menu), UFS, microSD | Display (7 of 8 in the score) | Call audio in a real call (path wired, not heard yet) |
| GPU: Panthor, GLES and Vulkan (PanVK) | Sleep: suspends and wakes, floor ~70 mA |
| Denial 0.7.3 shell and Settings | Stability: one reset after a GPU loss on wake (12-16), being chased | Image built Phonewave's way (Track C) |
| Touch, Power and volume keys, fingerprint unlock | Camera: rear and front photos, tap to focus | |
| Wi-Fi, Bluetooth (A2DP music, HFP calls) | Sensors: rotation and auto brightness; proximity claimed in a call | |
| Speaker, microphone, vibration | GPS: fixes up to 26 satellites; reaches Android apps, live fix in an app not seen yet | Screen off at the ear in a call (Denial's, not seen) |
| Battery gauge and charging, USB serial | Android apps through Droidloom | |
| Mobile data (5G/LTE), calls, SMS both ways | | |
| Linux-perpetua 7.3 kernel, Phonewave's ramdisk | | |

<p align="center"><img src="docs/media/charts/progress.svg" alt="Score over time" width="920"></p>

## On the phone

<p align="center">
<img src="docs/media/screens/clock.jpg" width="19%" alt="Clock">
<img src="docs/media/screens/calculator.jpg" width="19%" alt="Calculator">
<img src="docs/media/screens/calls.jpg" width="19%" alt="Calls">
<img src="docs/media/screens/recorder.jpg" width="19%" alt="Recorder">
<img src="docs/media/screens/settings.jpg" width="19%" alt="Settings">
</p>

Denial's own shell plus apps written for this port, all in its dot-matrix look with an orange accent:

- **Shell:** dot lock face with unlock seam, app launch animation, edge light for notifications and the assistant,
  quick settings, notification shade, app drawer with search, overview.
- **Apps:** Assistant (Claude Code with a voice sheet), Camera (with QR codes), Clock (alarms, timer, stopwatch),
  Weather, Calculator, Notes, Recorder, Contacts, Gallery, Sensors, and Settings → Style (CMF) for customization.
- **System:** `tetris-watch` (vitals and hang snapshots for long runs), `tetris-lmk` (closes cached Android apps under
  memory pressure), `tetris-btpower`, `tetris-torch`, the phone's own VNC server for remote control.

## Under the hood

<p align="center"><img src="docs/media/charts/architecture.svg" alt="Software stack: Denial, apps and Android on Arch Linux ARM, on Linux 7.3 (perpetua), on the boot shim and stock LK" width="920"></p>

<p align="center"><img src="docs/media/charts/boot.svg" alt="Boot: preloader, stock LK, boot shim, Linux 7.3, systemd, then Denial, tetris-modem and Droidloom" width="920"></p>

<p align="center"><img src="docs/media/charts/location.svg" alt="Location: GNSS engine, tetris-dmail over D-Bus, droidloom-devices, the Android GNSS HAL and the maps app; GeoClue for Linux apps" width="920"></p>

## Battery

<p align="center"><img src="docs/media/charts/power.svg" alt="Battery drain: 134 mA awake, 69 to 79 mA asleep" width="920"></p>
<p align="center"><img src="docs/media/charts/night.svg" alt="One night on battery: asleep 58 % of the time" width="920"></p>

## How it is built

Denial Mobile needs no port per device, only a working mainline kernel. Its phones share
[linux-perpetua](https://github.com/denialwm/linux-perpetua) and [phonewave](https://github.com/denialwm/phonewave),
one Arch Linux ARM image for all of them. This repository gets the CMF Phone 1 there in three steps.

<p align="center"><img src="docs/media/charts/tracks.svg" alt="Track A, fast proof: done. Track B, real port in linux-perpetua and phonewave: in progress. Track C, upstream: next" width="920"></p>

<p align="center"><img src="docs/media/charts/pipeline.svg" alt="Kernel: cmf-mainline, our patches, build-kernel.sh, boot_a. Denial: upstream, our patches, daily CI, pacman repository. Both end on the phone" width="920"></p>

The kernel is [cmf-mainline](https://github.com/rajmahavir/cmf-mainline) with our patches from
[`devices/tetris/kernel/`](devices/tetris/kernel). Denial is upstream's release with the patches in
[`denial-cmf/`](denial-cmf), rebuilt every day into the [Denial (CMF) pacman repository](https://github.com/taynotfound/cmf-denial/releases/tag/denial-repo).
The plan for Track B is in [docs/PORT-PLAN.md](docs/PORT-PLAN.md).

> [!WARNING]
> Read [docs/BOOT-tetris.md](docs/BOOT-tetris.md) before you flash anything. The stock LK rejects `fastboot boot`, so
> every kernel test is a flash of `boot_a`. Never write `lk`, `preloader`, the modem, NVRAM or calibration partitions.

## Where things are

<p align="center"><img src="docs/media/charts/repomap.svg" alt="Repository map: PORTING-cmf.md, ROADMAP-cmf.md, devices/tetris, denial-cmf, tools, docs, demo-edit, AGENTS.md" width="920"></p>

<p align="center">
<a href="PORTING-cmf.md"><b>Porting log</b></a> ·
<a href="ROADMAP-cmf.md"><b>Roadmap</b></a> ·
<a href="devices/tetris"><b>Device</b></a> ·
<a href="denial-cmf"><b>Denial build</b></a> ·
<a href="tools"><b>Tools</b></a> ·
<a href="docs"><b>Docs</b></a> ·
<a href="demo-edit"><b>Demo videos</b></a> ·
<a href="AGENTS.md"><b>Rules</b></a>
</p>

## Credits

<p align="center"><img src="docs/media/charts/credits.svg" alt="Built on cmf-mainline (rajmahavir), MT6878-Mainline, Serlk's Titan 2 port, postmarketOS (BotchedRPR, xxxvik-xakerxxx), Denial (Doctor Logix and contributors) and Arch Linux ARM" width="920"></p>

<p align="center">
<a href="https://github.com/rajmahavir/cmf-mainline">cmf-mainline</a> ·
<a href="https://github.com/MT6878-Mainline/linux">MT6878-Mainline</a> ·
<a href="https://github.com/denialwm/linux-perpetua">linux-perpetua</a> ·
<a href="https://github.com/denialwm/phonewave">phonewave</a> ·
<a href="https://archlinuxarm.org">Arch Linux ARM</a>
</p>

<br>

<p align="center"><sub>Every chart on this page is drawn by <a href="docs/media/charts/make.py"><code>docs/media/charts/make.py</code></a>
from the roadmap, the git history and the measurements in the porting log.<br>An add-on to Denial Mobile, not affiliated with Nothing.</sub></p>
