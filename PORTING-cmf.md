# Porting log (`tetris`)

## Phone

| | |
|---|---|
| Model | Nothing CMF Phone 1, A015, codename `tetris` |
| SoC | MediaTek MT6878 (Dimensity 7300), Mali-G615 MC2 |
| RAM / storage | *fill in* |
| Nothing OS build | *fill in (Settings → About)* |
| Bootloader | *locked / unlocked* |
| Slot for Linux | *undecided: `boot_a` (cmf-mainline) or `_b` (Denial convention)* |
| Backups | *none yet* |

## Current state

Research only (2026-12-13). Nothing built or flashed.

**Next step:** Day 0 of `docs/PORT-PLAN.md`: write down the firmware build, unlock, back up every partition. Then
track A step 1 (cmf-mainline kernel as `tetris-0001`).

## Log

### 2026-12-13: research baseline

- Found that the CMF already has a daily-usable mainline port (rajmahavir/cmf-mainline, Linux 7.2, Phosh) with GPU,
  Wi-Fi, BT, 5G, VoLTE, audio working. Denial Mobile runs on mainline kernels (linux-perpetua v7.3) and already on a
  Mali-G615 (tb373fu, MT6897, boot chain `mediatek-lk`).
- perpetua has only pinctrl for MT6878. The port is a forward-port of cmf-mainline's 19 patches + a tetris DTS with an
  fdt-handoff node. See `docs/RESEARCH-baseline.md`, `docs/PORT-PLAN.md`.
- Repo created with drafts of `devices/tetris/` for perpetua and phonewave.

## Test images

| Image | Date | Kernel / source | Flashed to | Result |
|---|---|---|---|---|
| — | | | | |
