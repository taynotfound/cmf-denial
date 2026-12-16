# Demo edits

Two music-video edits of Denial running on the CMF Phone 1. Every phone shot in them is a real screen recording taken on the
phone. The 3D phone, the dot tunnel, the dot-matrix words and every cut are rendered frame by frame in Three.js, timed to
the song.

| Edit | Song | Length | Watch | Concept |
|---|---|---|---|---|
| **Destroy it All** | YUJI, "Destroy it All" (slowed) | 34.7 s | [16:9](https://github.com/taynotfound/cmf-denial/releases/download/demo-edits/destroy_16x9.mp4) · [9:16](https://github.com/taynotfound/cmf-denial/releases/download/demo-edits/destroy_9x16.mp4) | [CONCEPT-2.md](CONCEPT-2.md) |
| **Phantom** | EsDeeKid & Rico Ace, "Phantom" | 32.7 s | [16:9](https://github.com/taynotfound/cmf-denial/releases/download/demo-edits/phantom_16x9_v2.mp4) · [9:16](https://github.com/taynotfound/cmf-denial/releases/download/demo-edits/phantom_9x16_v2.mp4) | [CONCEPT.md](CONCEPT.md) |

| Destroy it All | Phantom |
|---|---|
| ![Destroy it All](../docs/media/destroy-poster.jpg) | ![Phantom](../docs/media/phantom-poster.jpg) |

The video files are on the [demo-edits release](https://github.com/taynotfound/cmf-denial/releases/tag/demo-edits);
each is about 350 MB (x264 CRF 15, 60 fps), too large for git. `CONCEPT-2.md` ends with a comparison of the two edits.

## Layout

| Path | What |
|---|---|
| `src/` | Phantom: `edit.js` (scene, shot list), `render.mjs`, `events.py` (song analysis), `vnc.py` (touch input), `rec.sh` (one recording) |
| `src2/` | Destroy it All: `edit.js` with timed actions and the shot check, `events.py A0 A1`, `lib.sh` (the recording helpers) |
| `work/` | Not in git: raw recordings, extracted frames, `node_modules` |
| `out/` | Not in git: rendered videos |

## Making one

1. **Record on the phone.** `wf-recorder -g "0,0 617x1371" -r 30` records the full 1080x2400 screen. Without `-g`
   it records only the top-left 864x1920, because of the 1.75 output scale. Touches go through the phone's own VNC
   server (`vnc.py tap|swipe|hold|key`, 1.2 s after connecting, while the server creates its touch device). Set `W` and
   `KEY`, then source `src2/lib.sh` for `$R NAME SECONDS gestures…` (record), `$L APP` (launch) and `HOME_`.
2. **Analyse the song.** `events.py SONG audio.json A0 A1` (librosa) writes kick and snare onsets and band envelopes
   at 60 fps for the window `A0`..`A1`. Cut `audio.wav` from the same window with ffmpeg.
3. **Extract frames.** `ffmpeg -ss A -to B -i clip.mp4 -vf fps=30 -q:v 2 clips/NAME/%04d.jpg`, and put `[A, frame count]`
   in `CLIPS` in `edit.js`.
4. **Render.** Serve the folder (`python3 -m http.server 8766`; `src/` uses 8765), then
   `node render.mjs 1920 1080 out.mp4` or `node render.mjs 1080 1920 out.mp4`. Headless Chromium draws each frame on the
   GPU and pipes it to ffmpeg. `node render.mjs W H DIR 300,600` writes PNG stills of frames 300 and 600 instead.

## No early cuts

In `src2/edit.js`, each footage shot gives three values:
- `act`: the second of the recording where its UI action lands;
- `at`: the beat that action must land on;
- `done`: the second by which the action has finished.

When the page loads, it checks the whole shot list. If any shot is cut before its action is done, or needs frames that
were not extracted, the page throws and the render stops. The action times come from frame-difference curves of
each recording.

## Privacy

The recordings show the phone's home screen. The weather widget shows the city, and the lock screen shows the
notifications that were up at the time. Nothing else personal is in them: no Android apps, Gallery, Messages or
Contacts, and no camera view. The one notification sent for the shoot went out with Do Not Disturb off for that take only.
