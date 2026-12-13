# Working on this repo (Denial on CMF Phone 1, `tetris`)

- Read `PORTING-cmf.md` before starting: hardware facts, every test image, the current blocker and
  the next step. `docs/RESEARCH-baseline.md` says what already exists and where.
- Repo: github.com/taynotfound/cmf-denial, branch `main` only. Commit as
  `taynotfound <marztayron@gmail.com>`, set locally; no co-author lines.
- The user switches agents often. Update `PORTING-cmf.md` after each milestone and before stopping:
  commits, CI run IDs, exact build and boot results, unfinished work. Keep observations and guesses apart.
- Update the Score table in `ROADMAP-cmf.md` whenever a row changes. Credit only what was seen working on
  the phone; built but untested counts as 0.
- Number test images: `tetris-NNNN` (kernel/boot image builds), increasing, never reused.

## The phone

- `fastboot boot` is rejected by this LK. Every kernel test is a flash of a boot partition.
- Before the first flash: back up every partition (see `docs/BOOT-tetris.md`), keep the backups off the phone and
  out of git.
- Never touch `lk`, `preloader`, `md1img`, `modem_*`, `nt_*`, `nvram`, `nvdata`, `nvcfg`, `protect*`, `persist`, `seccfg`
  or the calibration partitions. Never run lplk (it replaces the bootloader) without the user saying so.
- Which slot holds Linux (`boot_a` like cmf-mainline, or `_b` like the Denial devices) is decided once by the
  user and written into `PORTING-cmf.md`. Do not switch slots or write the other slot without asking.
- Confirm every destructive step (formatting `userdata`, writing a slot) with the user before running it.

## Git hygiene

- Keep partition dumps, firmware, NVRAM, IMEI/serial numbers, MAC addresses, AVB keys and logs that contain them
  out of git. `refs/` (reference trees) and `vault/` (private files) are ignored.
- Vendor firmware is copied from the user's own phone at build time, never committed.
