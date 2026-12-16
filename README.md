# cmf-denial

**[Denial](https://github.com/denialwm) on the Nothing CMF Phone 1** (`tetris`, A015, MediaTek Dimensity 7300 / MT6878,
Mali-G615 MC2). Mainline Linux 7.2, Arch Linux ARM, Denial as the phone's shell. Android apps run in a container on
top; Android itself does not boot.

<p align="center"><img src="docs/media/charts/hero.svg" alt="74 % of the phone works under Denial: 4 days, 170 commits, 56 kernel test images, 31 kernel and DT patches" width="920"></p>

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

## Status

**74 % under Denial** (`tetris-0056`, 2026-12-16). The phone works as a daily driver for everything but the cellular
network. Only what was seen working on the phone counts; [ROADMAP-cmf.md](ROADMAP-cmf.md) has the score per area and
[PORTING-cmf.md](PORTING-cmf.md) the full log.

<p align="center"><img src="docs/media/charts/score.svg" alt="Score per area, from ROADMAP-cmf.md" width="920"></p>

| Works | Partly | Not yet |
|---|---|---|
| Boot (LK → shim → 7.2 on `boot_a`, dual boot menu), UFS, microSD | Display (7 of 8 in the score) | Calls, SMS, mobile data (the modem is up; waiting for a SIM) |
| GPU: Panthor, GLES and Vulkan (PanVK) | Sleep: suspends and wakes, floor ~70 mA | Earpiece and call audio (need the modem) |
| Denial 0.7.3 shell and Settings | Stability: rare resets, logged by `tetris-watch` | Official Denial image (perpetua + phonewave) |
| Touch, Power and volume keys, fingerprint unlock | Camera: rear and front photos, tap to focus | |
| Wi-Fi, Bluetooth (A2DP music, HFP calls) | Sensors: rotation and auto brightness; proximity not in a call | |
| Speaker, microphone, vibration | GPS: fixes up to 26 satellites; reaches Android apps, live fix in an app not seen yet | |
| Battery gauge and charging, USB serial | Android apps through Droidloom | |
| Modem: boots, IMEI and LTE signal over AT (no SIM yet) | | |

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

<p align="center"><img src="docs/media/charts/architecture.svg" alt="Software stack: Denial, apps and Android on Arch Linux ARM, on Linux 7.2, on the boot shim and stock LK" width="920"></p>

**Boot.** The stock bootloader cannot `fastboot boot`, so every kernel is flashed to `boot_a`:

```mermaid
flowchart LR
  P[preloader] --> LK[stock LK] --> SH[boot shim<br/>checks LK's modem handover] --> K[Linux 7.2<br/>cmf-mainline + our patches] --> SD[systemd<br/>Arch Linux ARM] --> D[Denial]
  SD --> M[tetris-modem<br/>CCCI fs and RPC helpers]
  SD --> A[Droidloom<br/>Android apps]
```

**Location.** Android apps get the phone's GPS through the same D-Bus interface Denial's own phones use:

```mermaid
flowchart LR
  G[GNSS engine<br/>mnld / t2-gnssd] -- NMEA --> L[tetris-location<br/>org.dmail.Location1] -- D-Bus --> DD[droidloom-devices] --> H[Android GNSS HAL] --> APP[Maps app]
  G -- NMEA --> GC[GeoClue] --> LA[Linux apps]
```

## Battery

<p align="center"><img src="docs/media/charts/power.svg" alt="Battery drain: 134 mA awake, 69 to 79 mA asleep" width="920"></p>
<p align="center"><img src="docs/media/charts/night.svg" alt="One night on battery: asleep 58 % of the time" width="920"></p>

Charts are drawn by [`docs/media/charts/make.py`](docs/media/charts/make.py) from the roadmap, git history and the
measurements in PORTING; run it again after a change.

## How it is built

Denial Mobile does not need a port per device, only a working mainline kernel. Its phones share
[linux-perpetua](https://github.com/denialwm/linux-perpetua) (mainline) and the userspace in
[phonewave](https://github.com/denialwm/phonewave) (one Arch Linux ARM image for every device).

The kernel is [rajmahavir/cmf-mainline](https://github.com/rajmahavir/cmf-mainline) (Linux 7.2, a patch series on
[MT6878-Mainline/linux](https://github.com/MT6878-Mainline/linux)) with our patches in `devices/tetris/kernel/`.
Denial comes from `denial-cmf/`: upstream's release plus our patches, rebuilt daily by CI into a pacman repository
(the [Denial (CMF) release](https://github.com/taynotfound/cmf-denial/releases/tag/denial-repo)).

| Track | What | State |
|---|---|---|
| **A. Fast proof** | cmf-mainline's kernel + Arch Linux ARM + Denial | done: this is what runs on the phone |
| **B. Real port** | `tetris` in linux-perpetua and phonewave | planned, [docs/PORT-PLAN.md](docs/PORT-PLAN.md) |
| **C. Upstream** | The device in denialwm's Install table | after B |

Before flashing anything, read [docs/BOOT-tetris.md](docs/BOOT-tetris.md): the stock LK rejects `fastboot boot`, so
every kernel test is a flash of `boot_a`, and some partitions (`lk`, `preloader`, modem, NVRAM, calibration) must never
be written.

## Layout

| Path | What |
|---|---|
| `PORTING-cmf.md` | Log: hardware facts, every test image and its result, current blocker, next step |
| `ROADMAP-cmf.md` | What is left, with the score |
| `AGENTS.md` | Rules for anyone (human or agent) working here |
| `devices/tetris/` | Everything device-specific: `kernel/` patches, `rootfs/` overlay, and one folder per app or service |
| `denial-cmf/` | Our Denial build: patches on upstream, `build.sh`, the repository key |
| `tools/` | Build, flash and install scripts (`build-kernel.sh`, `flash-boot.sh`, `install-*.sh`, …) |
| `docs/` | Research, boot chain, hardware, port plan, audits, wishes; `docs/media/` the README's screenshots and charts |
| `demo-edit/` | The demo videos: concepts, recording scripts and the Three.js renderer |

## Credits

Everything here builds on cmf-mainline (rajmahavir), MT6878-Mainline, Serlk's Titan 2 port (same SoC),
the postmarketOS port (BotchedRPR, xxxvik-xakerxxx) and Denial / linux-perpetua / phonewave (Doctor Logix and contributors).
