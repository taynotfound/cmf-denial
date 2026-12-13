#!/usr/bin/env python3
"""Ringtones and touch sounds for Denial on the CMF Phone 1, made from sine
partials so no recording needs a licence. Writes 48 kHz mono WAV files.

usage: make-sounds.py OUTDIR

  ring-denial.wav ring-glass.wav ring-pulse.wav ring-morning.wav
      one cycle each, about 3 s with its silence; calls-manager loops them
  touch.wav   a tap on something that acts
  key.wav     a key of the on-screen keyboard
"""
import math
import os
import random
import struct
import sys
import wave

RATE = 48000


def note(n):
    """Frequency of MIDI note n."""
    return 440.0 * 2 ** ((n - 69) / 12)


def tone(buf, start, freq, length, level, partials=((1, 1.0),), decay=4.0, attack=0.004):
    """Adds a struck tone: sine partials (ratio, weight), exponential decay."""
    s0 = int(start * RATE)
    n = int(length * RATE)
    if len(buf) < s0 + n:
        buf.extend([0.0] * (s0 + n - len(buf)))
    total = sum(w for _, w in partials)
    for i in range(n):
        t = i / RATE
        env = min(1.0, t / attack) * math.exp(-decay * t)
        v = 0.0
        for ratio, w in partials:
            # Higher partials die away faster, as on a struck bar.
            v += w * math.exp(-decay * (ratio - 1) * 0.6 * t) * math.sin(2 * math.pi * freq * ratio * t)
        buf[s0 + i] += level * env * v / total


def pad(buf, seconds):
    want = int(seconds * RATE)
    if len(buf) < want:
        buf.extend([0.0] * (want - len(buf)))


def write(path, buf, peak):
    top = max(abs(v) for v in buf) or 1.0
    # Short fades at both ends so a loop never clicks.
    fade = int(0.003 * RATE)
    for i in range(fade):
        buf[i] *= i / fade
        buf[-1 - i] *= i / fade
    with wave.open(path, 'wb') as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(RATE)
        w.writeframes(b''.join(struct.pack('<h', int(v / top * peak * 32767)) for v in buf))


MARIMBA = ((1, 1.0), (4, 0.25), (10, 0.06))
GLASS = ((1, 1.0), (2.76, 0.45), (5.40, 0.25), (8.93, 0.12))
SOFT = ((1, 1.0), (2, 0.18), (3, 0.05))


def denial():
    # Denial's own: a marimba figure, answered a fourth higher.
    b = []
    for i, n in enumerate((72, 76, 79, 76)):
        tone(b, 0.16 * i, note(n), 0.9, 0.8, MARIMBA, decay=5.5)
    for i, n in enumerate((77, 81, 84, 81)):
        tone(b, 0.9 + 0.16 * i, note(n), 0.9, 0.8, MARIMBA, decay=5.5)
    pad(b, 3.0)
    return b


def glass():
    # Two bright strikes and a lower answer, ringing out.
    b = []
    tone(b, 0.0, note(88), 1.6, 0.7, GLASS, decay=3.0)
    tone(b, 0.22, note(91), 1.6, 0.6, GLASS, decay=3.0)
    tone(b, 0.62, note(84), 2.0, 0.7, GLASS, decay=2.4)
    pad(b, 3.2)
    return b


def pulse():
    # The phone ring people know, in two soft pulse trains.
    b = []
    for burst in (0.0, 0.55):
        for k in range(6):
            t = burst + k * 0.07
            tone(b, t, note(81), 0.09, 0.6, SOFT, decay=18, attack=0.006)
            tone(b, t, note(85), 0.09, 0.4, SOFT, decay=18, attack=0.006)
    pad(b, 2.6)
    return b


def morning():
    # A slow rising pentatonic line, warm, getting a little louder.
    b = []
    line = (60, 62, 64, 67, 69, 72, 74, 76)
    for i, n in enumerate(line):
        tone(b, 0.2 * i, note(n), 1.2, 0.45 + 0.05 * i, SOFT, decay=3.2, attack=0.02)
    pad(b, 3.4)
    return b


def click(freq, length, level, seed):
    # A short damped tick with a touch of noise, like a soft switch.
    rnd = random.Random(seed)
    b = []
    tone(b, 0.0, freq, length, level, ((1, 1.0), (2.3, 0.4)), decay=900 / (length * 1000))
    for i in range(int(0.004 * RATE)):
        b[i] += 0.25 * level * rnd.uniform(-1, 1) * (1 - i / (0.004 * RATE))
    return b


def main():
    out = sys.argv[1]
    os.makedirs(out, exist_ok=True)
    for name, make in (('denial', denial), ('glass', glass), ('pulse', pulse), ('morning', morning)):
        write(os.path.join(out, f'ring-{name}.wav'), make(), 0.85)
    # Touch sounds are quiet next to the ring, as on other phones.
    write(os.path.join(out, 'touch.wav'), click(1900, 0.035, 1.0, 1), 0.30)
    write(os.path.join(out, 'key.wav'), click(2600, 0.025, 1.0, 2), 0.22)


if __name__ == '__main__':
    main()
