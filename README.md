# cmf-denial

Denial Mobile on the **Nothing CMF Phone 1** (`tetris`, A015, MediaTek Dimensity 7300 / MT6878, Mali-G615 MC2).

Status: **cmf-mainline's kernel boots on the phone; Denial not running yet.** See [ROADMAP-cmf.md](ROADMAP-cmf.md) for the score and
[PORTING-cmf.md](PORTING-cmf.md) for the log.

## Demo

Denial on the CMF Phone 1 (December 2026): quick settings, then the Sensors page.

- [Portrait (478x850)](docs/demo/demo-portrait.mp4)
- [Landscape (848x478)](docs/demo/demo-landscape.mp4)

## The short version

Denial Mobile does not need a port per device, only a working mainline kernel. Its phones share
[linux-perpetua](https://github.com/denialwm/linux-perpetua) (mainline, v7.3) and the userspace in
[phonewave](https://github.com/denialwm/phonewave) (one Arch Linux ARM image for every device).

The CMF Phone 1 already has a strong mainline port:
[rajmahavir/cmf-mainline](https://github.com/rajmahavir/cmf-mainline) runs Linux 7.2 + Ubuntu 26.04 + Phosh as a
daily phone (display, Panthor GPU, touch, Wi-Fi, Bluetooth, 5G data, VoLTE calls, audio, battery, sensors). Its kernel
is a 19-patch series on top of [MT6878-Mainline/linux](https://github.com/MT6878-Mainline/linux) `postmarketOS/v7.2`.

And perpetua already runs Denial on a **Mali-G615** (Lenovo Idea Tab Pro, MT6897) through the same **MediaTek LK**
boot chain the CMF uses.

So this project is mostly moving known-good work from one tree into another, not hardware bring-up.

## Plan in three tracks

| Track | What | Why |
|---|---|---|
| **A. Fast proof** | Boot cmf-mainline's kernel, put Arch Linux ARM + `denial` on the root, start the mobile session | Denial on screen in days, proves GPU/touch/Denial on this phone |
| **B. Real port** | Add `tetris` to linux-perpetua (`devices/tetris`) and phonewave (`devices/tetris`) by forward-porting cmf-mainline's patches to v7.3 | What an official Denial Mobile image needs |
| **C. Upstream** | Send the device to denialwm so it appears in the Install table | Other CMF owners get a flashable image |

Details: [docs/RESEARCH-baseline.md](docs/RESEARCH-baseline.md), [docs/PORT-PLAN.md](docs/PORT-PLAN.md).

## Layout

| Path | What |
|---|---|
| `PORTING-cmf.md` | Log: hardware facts, every test image and its result, current blocker, next step |
| `ROADMAP-cmf.md` | What is left, with a score |
| `AGENTS.md` | Rules for anyone (human or agent) working here |
| `docs/RESEARCH-baseline.md` | What exists for this phone and for Denial, with sources and pinned commits |
| `docs/BOOT-tetris.md` | How the stock LK boots an image, AVB, partitions, recovery |
| `docs/HARDWARE-tetris.md` | Component list with drivers and where each one comes from |
| `docs/PORT-PLAN.md` | Step by step for tracks A, B and C |
| `devices/tetris/` | Drafts of the perpetua and phonewave device files |
| `tools/fetch-references.sh` | Clones every reference tree at the pinned commit into `refs/` |
| `tools/patch-coverage.sh` | Shows which files of cmf-mainline's patches perpetua already has |

## Credits

Everything here builds on cmf-mainline (rajmahavir), MT6878-Mainline, Serlk's Titan 2 port (same SoC),
the postmarketOS port (BotchedRPR, xxxvik-xakerxxx) and Denial / linux-perpetua / phonewave (Doctor Logix and contributors).
