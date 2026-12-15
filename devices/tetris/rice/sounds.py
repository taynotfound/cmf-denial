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
        assert samples and len(samples) < RATE * 2, name
        write(os.path.join(out, name + ".wav"), samples)
    print(len(SOUNDS), "sounds in", out)
