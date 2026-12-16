# DESTROY IT ALL // DENIAL on CMF Phone 1: demo edit 2

Song: YUJI, "Destroy it All" (slowed). Two cuts: 16:9 (1920x1080) and 9:16 (1080x1920), 60 fps, 34.7 s.
Sources: `src2/` (edit.js, events.py, render.mjs, lib.sh for the phone takes).

## The part of the song

Analysis (librosa): one beat = 0.691 s; the snare lands on every 4th beat, so the edit cuts on that 2.76 s bar grid
(`bar(n) = 0.022 + n * 2.763` in edit time). The song has stutter gaps at 46.5 and 48.35 s, the bass leaves at 49.5 s,
53.0 to 54.9 s is near silence, and the loudest hit of the song lands at **55.3 s**, followed by an 808 roll (kicks
every ~0.17 to 0.35 s) until 58.0 s. The edit uses **44.2 to 77.4 s** (4 bars before the drop, 8 after) and a 1.5 s fade.

| Edit time | Song | Section |
|---|---|---|
| 0.0 to 2.8 | 44.2 | **LOCK**: the 3D phone shows home; Denial's dot lock face snaps on, on the kick at 1.16 |
| 2.8 to 5.5 | 47.0 | Full-frame push into the dot clock. The song's stutters freeze and tear the picture; the face dissolves as the bass leaves |
| 5.5 to 8.3 | 49.7 | **BREAK**: the stopwatch starts in the silence; MAINLINE / LINUX builds out of dots beside the phone |
| 8.3 to 11.07 | 52.5 | Macro on the ticking digits, fading to black; 0.12 s of black before the hit |
| 11.07 | 55.3 | **THE SLAM**: the unlock seam (the corgi wallpaper lifts) on the hit, orange-white flash, slices |
| 11.43 to 13.84 | 55.6 | **808 ROLL**: a new screen on every kick, flat and 3D in turn (12 screens, each mid-animation) |
| 13.84 to 30.42 | 58.0 | **MONTAGE**: notification + edge light, drawer build, kitty launch burst, fastfetch, NO ANDROID, quick settings, shade, phone wall, assistant + edge light, weather, overview |
| 30.42 to 34.29 | 74.6 | **OUTRO**: hero turn, DENIAL / ON CMF PHONE 1; the phone locks on the last snare (33.18), hard cut to black on the last kick |

## No early cuts

Edit 1 cut some actions before they finished. In edit 2 every footage shot says where its action is:
- `act`: the second of the recording where the UI action lands (the swipe's peak, the tap's burst).
- `at`: the beat it must land on.
- `done`: the second by which the action has finished.

The clip plays at 1x around `at`, so the action hits the beat. Shots that need it (the unlock, the stutter freezes,
the outro lock) use a `map` of [edit time, recording second] keys instead. When the page loads, a check runs over the
whole shot list. It throws, and the render stops, if a shot:
- cuts before its `done`, or
- needs frames outside what was extracted.

During the first build it caught two mistakes: montage bars one bar early, and the drop shot one frame short.

Montage shots are half a bar long (1.38 s). The cut falls on the bar or half-bar, the action on the beat after it, and
0.8 to 2 s of the finished state stays on screen.

Action times were measured from frame-difference curves of each recording plus 10 fps strips:
- the unlock seam starts at 7.9 s;
- the notification banner arrives at 2.3 s;
- the dock tap bursts at 2.68 s;
- the drawer builds from 2.6 to 3.2 s;
- the assistant sheet rises at 3.2 s.

## Footage (recorded on the phone)

Same recorder as edit 1 (`wf-recorder -g "0,0 617x1371"`, full 1080x2400, 30 fps), driven over the phone's VNC.
Recorded takes:
- **Lock and unlock**: `loginctl lock-sessions`, then the user unlocked with a fingerprint during the take.
- **Notification**: one notification via gdbus with Do Not Disturb off for the take; DND back on right after.
- Kitty launch from the dock, fastfetch, weather, stopwatch, notification shade, page swipe, overview.

fastfetch runs with `--logo-position top` and a fixed module list, so every line fits the portrait terminal (no wrapped
or cut lines, no IP address). The same take now replaces the old kitty clip in the Phantom edit (`phantom_*_v2.mp4`).

## Look

Same world as edit 1: dot tunnel, dot floor, dot words, halftone backdrop, #ff6a13 orange. Two differences:
- Edit 2 tells one story, locked, unlocked, and locked again at the end, so it opens and closes on the same dot face.
- The break is quiet: no tunnel speed, near-black, only the stopwatch counting.

## Phantom vs Destroy it All

| | Phantom (edit 1) | Destroy it All (edit 2) |
|---|---|---|
| Length | 32.7 s, 92 BPM | 34.7 s, ~87 BPM (slowed) |
| Build-up | 4 bars of tunnel + footage, then a 3 s bass dropout | 2 bars of lock face, then 5.5 s of near silence with a ticking stopwatch: longer, darker tension |
| The drop | QS footage on a spinning 3D phone, shockwave ring | The phone unlocks on the hit: an action of the phone itself is the slam |
| After the drop | Cuts on strong kicks, mostly 3D phone and wall | 808 roll with 11 screens in 2.4 s, then calm half-bar cuts with each UI action on a beat |
| Story | Tour of the shell | Locked, unlocked, locked again: opens and closes on the same dot face |
| Footage cut timing | By hand: some actions cut before they finished | Each action placed on a beat, and a load-time check rejects a cut before the action is done |
| Features shown | Home, drawer, QS, assistant, calculator, sensors, kitty, overview | Lock face, unlock seam, notification + edge light, drawer, dock launch burst, fastfetch, QS, shade, assistant + edge light, weather, overview, stopwatch, plus 6 more in the roll |
| Strongest at | Energy from the first second; spec words | The drop, and readable actions in the montage |
| Weaker at | Busy before the drop; a few shots cut mid-action | Slower first 11 s; the notification shot holds a static frame for its last ~1.5 s |
