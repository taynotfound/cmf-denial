# PHANTOM // DENIAL on CMF Phone 1: demo edit

Song: EsDeeKid & Rico Ace, "Phantom". Two cuts: 16:9 (1920x1080) and 9:16 (1080x1920), 60 fps, 32.7 s.

## The part of the song

Analysis (librosa, `src/events.py`): 92 BPM (one beat = 0.65 s), quiet intro until the first drop at 14.2 s. The best
moment is the **dropout at 51.4 s**: the bass stops for about 3 s (low-band energy falls from ~900 to ~5), then everything comes
back at **54.5 s**. The edit uses **44.1 s to 75.3 s** of the song, one 4-bar phrase before the dropout and 8 bars after it.
A 1.5 s audio fade follows.

| Edit time | Song | Section |
|---|---|---|
| 0.0 to 7.3 | 44.1 to 51.4 | **SIGNAL**: build-up. A 3D phone in a tunnel of orange dots. Cuts on the kicks, the footage cut against dot-matrix words |
| 7.3 to 10.4 | 51.4 to 54.5 | **SILENCE**: the bass drops out. The phone turns face-on, the assistant shows "Listening…" and DENIAL forms from scattered dots. Everything slows down. The screen goes black for 0.12 s before the hit |
| 10.4 | 54.5 | **THE SLAM**: orange-white flash, shockwave ring, the phone spins 360°, glitch slices, camera shake |
| 10.4 to 27.2 | 54.5 to 71.3 | **MONTAGE**: a cut on every strong kick, through four shot types (below). Spec words between them: LINUX 7.2, DIMENSITY 7300, DENIAL 0.7.3, NO ANDROID |
| 27.2 to 32.7 | 71.3 to 76.8 | **OUTRO**: hero turn of the phone, "DENIAL / ON CMF PHONE 1" in dots. An orange flash on the last hit, a dot scatter, then a cut to black |

## Look

The edit borrows the look of the phone. Denial's dot-matrix clock, the orange accent and the black UI become the look of
the edit. Every graphic is made of dots: the tunnel, the floor, the words, the halftone backdrop behind the full-frame
footage. The palette is #ff6a13 orange, white and near-black.

Four shot types:
- **A, full-frame footage**: a clean recording of the phone screen, punch-zoomed on the cut. In 16:9 it sits as a tall
  panel over a halftone-dot copy of itself.
- **B, 3D phone**: a modelled CMF Phone 1 with the recorded footage as its screen texture (rounded body, orange corner dial and screws on
  the back). Each shot has its own camera move: reveal, low hero, dutch, macro sweep, top-down and fast orbit.
- **C, phone wall**: 25 phones in a 5x5 grid, each playing a different clip. The wall pops in, the camera flies across it or spins around it.
- **D, dot words**: a word in dots flies together out of a scatter in 0.25 s and blows apart just before the next cut.

Driven by the audio, frame-exact: kick and snare onsets and band energy (`audio.json`) set the chromatic aberration,
bloom, shake, FOV pulse, screen brightness, tunnel speed and glitch slices.

## Footage (recorded on the phone)

`wf-recorder -g "0,0 617x1371"` on the phone (30 fps, full 1080x2400; without `-g` it records only the top-left 864x1920 because of the 1.75 output scale), driven by scripted touches over the phone's own VNC (`src/vnc.py`,
`src/rec.sh`). Clips: home (dot clock), app drawer build-in, quick settings pull-down, assistant sheet (Listening, edge light,
a reply), Calculator, Sensors, kitty + fastfetch, the overview.

## Pipeline

1. `src/events.py`: song, then beats, kicks, snares and band envelopes at 60 fps (`audio.json`)
2. `src/rec.sh` + `src/vnc.py`: the phone clips, cut into JPEG frames
3. `src/edit.js`: a Three.js scene with bloom and custom post-processing. `renderFrame(f)` is deterministic (no real-time clock)
4. `src/render.mjs`: headless Chromium on the GPU renders every frame and pipes it into ffmpeg (x264 CRF 15 + AAC 320k)
