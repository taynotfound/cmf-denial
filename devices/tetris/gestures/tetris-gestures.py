#!/usr/bin/python3 -I
"""Motion gestures for Settings → Gestures (CMF), from the accelerometer (icm4n607 behind the SCP, iio:device0).

  Face down for Do Not Disturb (tetris_gestures.flip, default on): lying face down for 2 s turns Denial's
  Do Not Disturb on; picking the phone up turns it off again, but only if this turned it on.
  Chop twice for the torch (tetris_gestures.chop, default off): two quick chops along the phone's
  long axis switch the rear torch on or off (tetris-torch).

Runs as the session user (user service). Reads the options from ~/.config/denial/settings.json and polls the
sensor only while some gesture is on: 2 Hz for the flip alone, 20 Hz with the chop.

  tetris-gestures.py            run
  tetris-gestures.py --selftest check the detectors on made-up samples
"""
import json, os, socket, sys, time

IIO = "/sys/bus/iio/devices/iio:device0"
SETTINGS = os.path.expanduser("~/.config/denial/settings.json")
TORCH = "/run/tetris-torch.sock"
G = 9.81
DEFAULTS = {"tetris_gestures.flip": True, "tetris_gestures.chop": False}


class Flip:
    """Face down (z under -0.8 g, x and y small) held for HOLD s; face up again ends it."""
    HOLD = 2.0

    def __init__(self):
        self.since, self.down = None, False

    def feed(self, t, x, y, z):
        """'down', 'up' or None for one sample in m/s²."""
        face_down = z < -0.8 * G and abs(x) < 0.35 * G and abs(y) < 0.35 * G
        if not self.down:
            if not face_down:
                self.since = None
                return None
            self.since = self.since if self.since is not None else t
            if t - self.since >= self.HOLD:
                self.down = True
                return "down"
            return None
        if z > -0.3 * G:  # lifted or turned over: a clear change, not a wobble
            self.down, self.since = False, None
            return "up"
        return None


class Chop:
    """Two swings along y (the long axis), 1.2 g away from its running mean (gravity), 0.15-0.7 s apart."""
    PEAK, GAP_MIN, GAP_MAX, REST = 1.2 * G, 0.15, 0.7, 1.5

    def __init__(self):
        self.peaks, self.armed, self.quiet_until, self.mean = [], True, 0.0, None

    def feed(self, t, x, y, z):
        """True once a double chop completes."""
        self.mean = y if self.mean is None else self.mean
        d = y - self.mean
        self.mean += 0.05 * d  # slow: follows how the phone is held, not the chop
        if t < self.quiet_until:
            return False
        swing = abs(d) > self.PEAK
        if swing and self.armed:
            self.armed = False
            self.peaks = [p for p in self.peaks if t - p <= self.GAP_MAX] + [t]
            if len(self.peaks) >= 2 and self.peaks[-1] - self.peaks[-2] >= self.GAP_MIN:
                self.peaks, self.quiet_until = [], t + self.REST
                return True
        elif abs(d) < 0.6 * G:
            self.armed = True
        return False


def options():
    opts = dict(DEFAULTS)
    try:
        with open(SETTINGS) as f:
            plugins = json.load(f).get("plugins", {})
    except (OSError, ValueError):
        return opts
    for k, v in DEFAULTS.items():
        if isinstance(plugins.get(k), bool):
            opts[k] = plugins[k]
    return opts


def dnd(value=None):
    """Denial's Do Not Disturb; sets it when value is given (an outside edit Denial picks up)."""
    with open(SETTINGS) as f:
        doc = json.load(f)
    cur = bool(doc.get("notifications", {}).get("doNotDisturb", False))
    if value is None or value == cur:
        return cur
    doc.setdefault("notifications", {})["doNotDisturb"] = value
    tmp = SETTINGS + ".tetris-gestures"
    with open(tmp, "w") as f:
        json.dump(doc, f, indent=2)
    os.replace(tmp, SETTINGS)
    return value


def torch(cmd):
    s = socket.socket(socket.AF_UNIX)
    s.settimeout(3)
    try:
        s.connect(TORCH)
        s.sendall(cmd.encode() + b"\n")
        return s.recv(16).decode().strip()
    finally:
        s.close()


def main():
    files = [open(f"{IIO}/in_accel_{a}_raw") for a in "xyz"]
    scale = float(open(f"{IIO}/in_accel_scale").read())
    flip, chop, we_set_dnd = Flip(), Chop(), False
    opts, opts_at = options(), 0.0
    while True:
        now = time.monotonic()
        if now - opts_at > 5:
            opts, opts_at = options(), now
        if not (opts["tetris_gestures.flip"] or opts["tetris_gestures.chop"]):
            time.sleep(5)
            continue
        vals = []
        for f in files:
            f.seek(0)
            vals.append(int(f.read()) * scale)
        x, y, z = vals
        if opts["tetris_gestures.flip"]:
            ev = flip.feed(now, x, y, z)
            try:
                if ev == "down" and not dnd():
                    dnd(True)
                    we_set_dnd = True
                    print("tetris-gestures: face down, Do Not Disturb on", flush=True)
                elif ev == "up" and we_set_dnd:
                    dnd(False)
                    we_set_dnd = False
                    print("tetris-gestures: picked up, Do Not Disturb off", flush=True)
            except (OSError, ValueError) as e:
                print(f"tetris-gestures: settings: {e}", file=sys.stderr, flush=True)
        if opts["tetris_gestures.chop"] and chop.feed(now, x, y, z):
            try:
                state = torch("state")
                print(f"tetris-gestures: chop, torch {torch('off' if state == 'on' else 'on')}", flush=True)
            except OSError as e:
                print(f"tetris-gestures: torch: {e}", file=sys.stderr, flush=True)
        time.sleep(0.05 if opts["tetris_gestures.chop"] else 0.5)


def selftest():
    f, t = Flip(), 0.0
    assert f.feed(t, 0, 0, G) is None
    for i in range(5):  # face down 2 s at 2 Hz
        r = f.feed(t + i * 0.5, 0.3, -0.2, -9.7)
    assert r == "down", r
    assert f.feed(3.0, 1.0, 0.5, -8.0) is None  # a wobble keeps it down
    assert f.feed(3.5, 0, 5, 6) == "up"
    f = Flip()
    assert all(f.feed(i * 0.5, 0, 0, -9.7) is None for i in range(4))  # only 1.5 s
    assert f.feed(1.8, 0, 0, 9.8) is None and f.feed(2.5, 0, 0, -9.7) is None
    c = Chop()
    rest = [(i * 0.05, 9.8) for i in range(20)]  # held upright: gravity on y
    seq = [(1.00, 25), (1.05, 10), (1.10, 9.8), (1.30, 9.8), (1.35, -5), (1.40, 9.8)]
    assert not any(c.feed(t, 0, y, 0) for t, y in rest)
    assert [c.feed(t, 0, y, 0) for t, y in seq] == [False, False, False, False, True, False]
    c = Chop()  # one chop, then nothing
    assert not any(c.feed(t, 0, y, 0) for t, y in rest + [(1.0, 25), (1.05, 9.8), (2.0, 9.8)])
    c = Chop()  # two peaks too far apart
    assert not any(c.feed(t, 0, y, 0) for t, y in rest + [(1.0, 25), (1.1, 9.8), (1.9, 25)])
    c = Chop()  # walking: y around 1 g, no 1.2 g swings
    assert not any(c.feed(i * 0.05, 1, 9.8 + 2 * (i % 3), 1) for i in range(60))
    print("ok")


if __name__ == "__main__":
    selftest() if sys.argv[1:] == ["--selftest"] else main()
