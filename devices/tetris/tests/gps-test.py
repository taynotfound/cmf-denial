#!/usr/bin/python3 -I
"""GPS test (Settings → Tests (CMF) → GPS test): reads the GNSS engine's NMEA and keeps a notification up
to date: satellites seen and used, time to the first fix, accuracy, and how far the phone has moved since.
Runs until the switch goes off or after an hour. Log: ~/.local/state/cmf/gps-test.log (stays on the phone)."""
import json, math, os, signal, socket, subprocess, sys, time

SOCK = "/run/t2-gnss/nmea.sock"
LOG = os.path.expanduser("~/.local/state/cmf/gps-test.log")
LIMIT = 3600
nid = 0


def notify(body, urgency=1):
    global nid
    out = subprocess.run(
        ["gdbus", "call", "--session", "-d", "org.freedesktop.Notifications", "-o", "/org/freedesktop/Notifications",
         "-m", "org.freedesktop.Notifications.Notify", "GPS test", str(nid), "find-location", "GPS test", body,
         "[]", "{'urgency': <byte %d>, 'transient': <true>}" % urgency, "0"],
        capture_output=True, text=True)
    if out.returncode == 0 and out.stdout.startswith("(uint32 "):
        nid = int(out.stdout[8:].split(",")[0])


def switch_off():
    """The switch goes back off when the test ends by itself."""
    s = socket.socket(socket.AF_UNIX)
    s.connect(f"/run/user/{os.getuid()}/denial/control.sock")

    def call(method, params=None):
        q = {"version": 1, "id": 1, "method": method}
        if params is not None:
            q["params"] = params
        s.sendall((json.dumps(q) + "\n").encode())
        b = b""
        while not b.endswith(b"\n"):
            c = s.recv(65536)
            if not c:
                break
            b += c
        return json.loads(b)
    r = call("settings.document.get")["result"]
    d = json.loads(r["document"])
    d.setdefault("plugins", {})["tetris_tests.gps"] = False
    call("settings.document.apply", {"expected_revision": r["revision"], "document": json.dumps(d)})


def degrees(v, hemi):
    if not v:
        return None
    dot = v.index(".")
    x = float(v[:dot - 2]) + float(v[dot - 2:]) / 60
    return -x if hemi in "SW" else x


def metres(a, b):
    la1, lo1, la2, lo2 = map(math.radians, (*a, *b))
    h = math.sin((la2 - la1) / 2) ** 2 + math.cos(la1) * math.cos(la2) * math.sin((lo2 - lo1) / 2) ** 2
    return 2 * 6371000 * math.asin(math.sqrt(h))


def clock(s):
    return "%d:%02d" % (s // 60, s % 60)


def parse(line, st):
    """Updates st from one NMEA sentence; returns True when a GGA closed a second."""
    if "*" in line:
        line = line[:line.index("*")]
    f = line.split(",")
    kind = f[0][3:] if f[0].startswith("$") else ""
    if kind == "GSV" and len(f) > 3 and f[3].isdigit():
        # L1 and L5 report the same satellites in separate GSV runs: keep the larger count per system.
        st["seen"][f[0][1:3]] = max(st["seen"].get(f[0][1:3], 0), int(f[3]))
    elif kind == "GSA" and len(f) > 15:
        st["used"].update(x for x in f[3:15] if x)
    elif kind == "GGA" and len(f) > 9:
        st["fix"] = f[6] not in ("", "0")
        st["pos"] = (degrees(f[2], f[3]), degrees(f[4], f[5])) if st["fix"] else None
        st["hdop"] = float(f[8]) if f[8] else None
        return True
    elif kind == "ACCURACY" and len(f) > 1:
        try:
            st["acc"] = float(f[1])
        except ValueError:
            pass
    return False


def selftest():
    st = {"seen": {}, "used": set()}
    for l in ["$GPGSV,3,1,11,05,40,083,46,13,30,110,40,15,12,250,,18,60,300,44*7A",
              "$GNGSA,A,3,05,13,18,,,,,,,,,,1.8,0.9,1.5,1*00",
              "$GNACCURACY,7.5,1,2,3*00",
              "$GNGGA,123140.999,5230.0000,N,01324.0000,E,1,3,0.9,37.0,M,13.0,M,,*51"]:
        parse(l, st)
    assert st["seen"] == {"GP": 11} and st["used"] == {"05", "13", "18"} and st["acc"] == 7.5
    assert abs(st["pos"][0] - 52.5) < 1e-9 and abs(st["pos"][1] - 13.4) < 1e-9 and st["fix"]
    assert 110 < metres((52.5, 13.4), (52.501, 13.4)) < 112
    print("ok")


def main():
    os.makedirs(os.path.dirname(LOG), exist_ok=True)
    log = open(LOG, "a", buffering=1)
    start = time.monotonic()
    log.write(f"# GPS test started {time.strftime('%F %T')}\n")
    notify("Starting: go outside, under open sky. The first fix can take a few minutes.")
    # Switched off: say so in the notification, with what was found.
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
    try:
        run(start, log)
    finally:
        done = time.monotonic() - start >= LIMIT
        summary = ("Done after an hour. " if done else f"Stopped after {clock(int(time.monotonic() - start))}. ") + (
            f"First fix after {clock(int(R['first_at']))}, moved up to {R['far']:.0f} m."
            if R["first"] else "No fix.")
        notify(summary, 2)
        log.write(f"# {summary}\n")
        if done:
            switch_off()


R = {"first": None, "first_at": 0, "far": 0.0}


def run(start, log):
    first = first_at = None
    far = 0.0
    shown = 0.0
    st = {"seen": {}, "used": set(), "fix": False, "pos": None, "hdop": None, "acc": None}
    while time.monotonic() - start < LIMIT:
        try:
            s = socket.socket(socket.AF_UNIX)
            s.connect(SOCK)
            f = s.makefile("r", errors="replace")
        except OSError as e:
            notify(f"The GPS engine is not running ({e.strerror}). Trying again.")
            time.sleep(10)
            continue
        for line in f:
            log.write(line)
            if not parse(line.strip(), st):
                continue
            seen, used = sum(st["seen"].values()), len(st["used"])
            now = time.monotonic() - start
            if st["fix"] and first is None:
                first, first_at = st["pos"], now
                notify(f"First fix after {clock(int(now))}. {used} satellites used"
                       + (f", ±{st['acc']:.0f} m" if st["acc"] and st["acc"] < 9000 else "") + ".", 2)
                log.write(f"# first fix after {now:.0f} s\n")
                shown = now
            if st["fix"] and first:
                far = max(far, metres(first, st["pos"]))
            R.update(first=first, first_at=first_at or 0, far=far)
            if now - shown >= 5:
                shown = now
                if first is None:
                    body = f"{clock(int(now))}: {seen} satellites seen, {used} used. No fix yet."
                else:
                    acc = f", ±{st['acc']:.0f} m" if st["acc"] and st["acc"] < 9000 else ""
                    state = "Fix" if st["fix"] else "Fix lost"
                    body = (f"{state}{acc}. {used} of {seen} satellites used. First fix after "
                            f"{clock(int(first_at))}; moved up to {far:.0f} m since.")
                notify(body)
            st["seen"], st["used"] = {}, set()
            if now >= LIMIT:
                break
        s.close()


if __name__ == "__main__":
    selftest() if sys.argv[1:] == ["--selftest"] else main()
