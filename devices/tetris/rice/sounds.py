"""Our dot-matrix sounds: short, soft blips. Writes WAVs (48 kHz mono 16-bit) into a folder.
usage: python3 -I sounds.py OUT_DIR
notify-*.wav are the notification choices, charge-*.wav the charger ones (Settings → Style (CMF))."""
import math, os, struct, sys, wave

RATE = 48000


def tone(freq, dur, vol=0.5, shape="sine", attack=0.004, release=None, bend=0.0):
    """One blip: a tone with a quick attack and an exponential tail; bend slides the pitch (octaves)."""
    n = int(RATE * dur)
    release = release or dur * 0.5
    out = []
    phase = 0.0
    for i in range(n):
        t = i / RATE
        f = freq * 2 ** (bend * t / dur)
        phase += 2 * math.pi * f / RATE
        if shape == "sine":
            s = math.sin(phase)
        else:  # soft square: a few odd harmonics, rounder than a real square
            s = sum(math.sin(phase * k) / k for k in (1, 3, 5, 7)) * 0.9
        env = min(1.0, t / attack) * math.exp(-max(0.0, t - attack) / release * 3)
        out.append(s * env * vol)
    return out


def rest(dur):
    return [0.0] * int(RATE * dur)


def mix(*parts):
    n = max(len(p) for p in parts)
    return [sum(p[i] for p in parts if i < len(p)) for i in range(n)]


def seq(*parts):
    out = []
    for p in parts:
        out += p
    return out


NOTES = {"C": 0, "D": 2, "E": 4, "F": 5, "G": 7, "A": 9, "B": 11}


def hz(note):
    """'A4' is 440 Hz; 'C#5', 'Bb3' work too."""
    name, octave = note[:-1], int(note[-1])
    semis = NOTES[name[0]] + name[1:].count("#") - name[1:].count("b")
    return 440 * 2 ** ((semis - 9) / 12 + octave - 4)


def noise(dur, vol, release, seed):
    """A hiss for drums: white noise with a fast tail (seeded, so every build is the same)."""
    import random
    r = random.Random(seed)
    return [(r.random() * 2 - 1) * vol * math.exp(-i / RATE / release * 3) for i in range(int(RATE * dur))]


def kick(vol=0.9):
    return tone(110, 0.2, vol, release=0.09, bend=-1.4)


def snare(vol=0.5):
    return mix(noise(0.16, vol, 0.07, 7), tone(190, 0.08, vol * 0.6, release=0.04))


def hat(vol=0.18):
    return noise(0.04, vol, 0.015, 3)


def song(bpm, bars, parts, repeats=4):
    """A tune on a grid of 16th notes, [bars] of 4/4, played [repeats] times. [parts] is a list of
    (step, samples). A tail past the end wraps to the start, so the file loops without a click."""
    step = 60 / bpm / 4
    n = int(RATE * step * 16 * bars)
    buf = [0.0] * n
    for at, samples in parts:
        start = int(RATE * step * at)
        for i, v in enumerate(samples):
            buf[(start + i) % n] += v
    return buf * repeats


def line(notes, steps, vol, shape="sine", hold=0.9, release=None, start=0, step_s=None):
    """A melody: [notes] ('-' rests) each [steps] 16ths long (a list, or one number for all)."""
    out, at = [], start
    for i, note in enumerate(notes):
        k = steps[i] if isinstance(steps, (list, tuple)) else steps
        if note != "-":
            for one in note.split("+"):  # 'C4+E4+G4' is a chord
                out.append((at, tone(hz(one), step_s * k * hold, vol, shape, attack=0.006, release=release)))
        at += k
    return out


def sunrise():
    """Gentle and warm, 84 bpm: Cmaj7, Am7, Fmaj7, G; a bell melody over a slow arpeggio."""
    bpm = 84; st = 60 / bpm / 4
    parts = []
    chords = [("C3", "E4 G4 B4 E5"), ("A2", "C4 E4 G4 C5"), ("F2", "A3 C4 E4 A4"), ("G2", "B3 D4 G4 B4")]
    for bar, (root, arp) in enumerate(chords):
        parts += line([root], 16, 0.35, step_s=st, hold=1, release=0.9, start=bar * 16)
        parts += line(arp.split() * 2, 2, 0.12, step_s=st, hold=1.6, release=0.35, start=bar * 16)
    lead = ["E5", "G5", "-", "B5", "A5", "-", "G5", "E5",
            "C5", "-", "E5", "D5", "C5", "A4", "-", "-",
            "A4", "C5", "E5", "-", "D5", "C5", "A4", "C5",
            "B4", "-", "D5", "-", "G5", "-", "-", "-"]
    parts += line(lead, 2, 0.32, step_s=st, hold=1.5, release=0.45)
    return song(bpm, 4, parts)


def groove():
    """Upbeat, 112 bpm: Am, F, C, G with kick, snare, hats, a plucked bass and a square hook."""
    bpm = 112; st = 60 / bpm / 4
    parts = []
    roots = ["A2", "F2", "C3", "G2"]
    for bar, root in enumerate(roots):
        o = bar * 16
        for b in range(4):
            parts.append((o + b * 4, kick()))
            parts.append((o + b * 4 + 2, hat()))
        parts += [(o + 4, snare()), (o + 12, snare())]
        up = root[:-1] + str(int(root[-1]) + 1)
        parts += line([root, "-", root, up, "-", root, up, root], 2, 0.4, "square", step_s=st, hold=0.6,
                      release=0.08, start=o)
    hook = ["A4", "-", "C5", "E5", "-", "D5", "C5", "-", "F4", "-", "A4", "C5", "-", "A4", "G4", "-",
            "E4", "-", "G4", "C5", "-", "E5", "D5", "-", "D5", "-", "B4", "G4", "-", "A4", "B4", "-"]
    parts += line(hook, 2, 0.22, "square", step_s=st, hold=0.8, release=0.12)
    return song(bpm, 4, parts)


def chip():
    """Bright and fast, 150 bpm: C, Am, F, G as 16th-note arpeggios under a chip lead."""
    bpm = 150; st = 60 / bpm / 4
    parts = []
    arps = ["C4 E4 G4 C5", "A3 C4 E4 A4", "F3 A3 C4 F4", "G3 B3 D4 G4"]
    for rep in range(2):  # 8 bars: the arpeggios twice, a new lead line the second time
        for bar, arp in enumerate(arps):
            o = (rep * 4 + bar) * 16
            parts += line(arp.split() * 4, 1, 0.1, "square", step_s=st, hold=0.7, release=0.03, start=o)
            parts += line([arp.split()[0][:-1] + "2"] * 4, 4, 0.35, step_s=st, hold=0.5, release=0.06, start=o)
            parts += [(o + 2, hat(0.12)), (o + 6, hat(0.12)), (o + 10, hat(0.12)), (o + 14, hat(0.12))]
    lead = ["G5", "-", "E5", "G5", "C6", "-", "B5", "G5", "A5", "-", "E5", "-", "C5", "E5", "A5", "-",
            "F5", "-", "A5", "C6", "A5", "-", "F5", "-", "G5", "B5", "D6", "-", "B5", "-", "G5", "-",
            "E5", "G5", "C6", "-", "E6", "-", "D6", "C6", "C6", "-", "A5", "-", "E5", "-", "A5", "C6",
            "A5", "-", "C6", "-", "F5", "A5", "C6", "-", "D6", "-", "B5", "-", "G5", "-", "-", "-"]
    parts += line(lead, 2, 0.2, "square", step_s=st, hold=0.85, release=0.1)
    return song(bpm, 8, parts, repeats=3)


SOUNDS = {
    # Two dots, the second higher.
    "notify-dots": lambda: seq(tone(1320, 0.07, 0.45, "square"), rest(0.05), tone(1760, 0.11, 0.45, "square")),
    # One clean bell-like blip with an octave over it.
    "notify-chime": lambda: mix(tone(1046, 0.5, 0.45, release=0.18), tone(2093, 0.35, 0.15, release=0.1)),
    # Three quick dots falling.
    "notify-cascade": lambda: seq(*(seq(tone(f, 0.05, 0.4, "square"), rest(0.035)) for f in (1975, 1568, 1318))),
    # A soft low pulse, for quiet places.
    "notify-pulse": lambda: tone(440, 0.28, 0.6, release=0.12, bend=0.3),
    # Four dots climbing, the last one held.
    # The alarm: four quick dots and a high one, about 1.4 s; the helper loops it.
    "alarm-dots": lambda: seq(*(seq(tone(1568, 0.08, 0.85, "square"), rest(0.07)) for _ in range(4)),
                              rest(0.1), tone(2093, 0.22, 0.85, "square"), rest(0.35)),
    "alarm-rise": lambda: seq(*(seq(tone(f, 0.11, 0.8, "square"), rest(0.03)) for f in (784, 988, 1175, 1568)),
                              rest(0.45)),
    "alarm-bells": lambda: seq(mix(tone(1318, 0.6, 0.6, release=0.4), tone(1976, 0.5, 0.3, release=0.3)),
                               mix(tone(1046, 0.7, 0.6, release=0.5), tone(1568, 0.6, 0.3, release=0.4))),
    "alarm-classic": lambda: seq(*(seq(tone(2600, 0.09, 0.8, "square"), rest(0.06)) for _ in range(4)), rest(0.6)),
    "alarm-gentle": lambda: seq(tone(523, 0.5, 0.7, release=0.3, bend=0.12), tone(659, 0.6, 0.7, release=0.4, bend=0.1),
                                rest(0.3)),
    # Music: tunes of 8-15 s, each written out three or four times (about 30 s a file).
    "alarm-sunrise": sunrise,
    "alarm-groove": groove,
    "alarm-chip": chip,
    "charge-rise": lambda: seq(*(seq(tone(f, 0.06, 0.35, "square"), rest(0.03)) for f in (523, 659, 784)),
                               tone(1046, 0.3, 0.4, "square", release=0.12)),
    # A slide up, like power flowing in.
    "charge-sweep": lambda: tone(330, 0.45, 0.45, release=0.25, bend=1.5),
}


def write(path, samples):
    peak = max(1e-9, max(abs(s) for s in samples))
    k = min(1.0, 0.9 / peak)
    with wave.open(path, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(RATE)
        w.writeframes(b"".join(struct.pack("<h", int(s * k * 32767)) for s in samples + rest(0.02)))


if __name__ == "__main__":
    out = sys.argv[1]
    os.makedirs(out, exist_ok=True)
    for name, make in SOUNDS.items():
        samples = make()
        # Blips stay short; alarm tunes are long on purpose.
        assert samples and (name.startswith("alarm-") or len(samples) < RATE * 2), name
        write(os.path.join(out, name + ".wav"), samples)
    print(len(SOUNDS), "sounds in", out)
