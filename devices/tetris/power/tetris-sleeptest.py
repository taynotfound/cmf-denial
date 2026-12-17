#!/usr/bin/python3 -I
"""Sleep test on battery: chase the reset after a GPU loss on wake (PORTING 2026-12-16).

While the phone runs from its battery (at 30 % or more), the screen is off and nobody touched it
for 2 minutes, it sleeps (s2idle) for 5-10 minutes woken by the RTC, then presses Power through a
temporary uinput device so Denial lights the panel and draws on the GPU, as a real wake does. After
8 s it looks for GPU errors in the journal and presses Power again to blank. A wake by the user (the
panel is on after the wake) or a touch ends the cycle without pressing anything. At most 24 cycles
per unplug. Every cycle logs one `sleeptest:` line.

  tetris-sleeptest.py            run (as root)
  tetris-sleeptest.py --selftest check the decision logic
"""
import fcntl, json, os, random, struct, subprocess, sys, time

BATTERY = "/sys/class/power_supply/cmf-battery"
CTL = "/usr/local/lib/cmf-power/denial-ctl.py"
MAX_CYCLES, MIN_LEVEL, QUIET_S = 24, 30, 120
GPU_BAD = ("timeout", "fault", "reset", "error", "fail")


def read(path, default=None):
    try:
        with open(path) as f:
            return f.read().strip()
    except OSError:
        return default


def may_sleep(status, level, screen_on, quiet_s, cycles):
    """Whether to start a cycle now."""
    return (status == "Discharging" and level is not None and level >= MIN_LEVEL
            and screen_on is False and quiet_s >= QUIET_S and cycles < MAX_CYCLES)


def touches():
    with open("/proc/interrupts") as f:
        for line in f:
            if line.rstrip().endswith("ft3519"):
                return sum(int(x) for x in line.split()[1:9] if x.isdigit())
    return 0


def screen_on():
    """The built-in panel's DPMS state from Denial, or None without a session."""
    try:
        r = subprocess.run(["runuser", "-u", "tay", "--", "/usr/bin/python3", "-I", CTL, "outputs.get"],
                           env={"XDG_RUNTIME_DIR": "/run/user/1000", "PATH": "/usr/bin"},
                           capture_output=True, text=True, timeout=20)
        for o in json.loads(r.stdout)["result"]["outputs"]:
            if o["name"].startswith("DSI"):
                return bool(o["enabled"] and o["powered"])
    except (subprocess.TimeoutExpired, ValueError, KeyError, TypeError):
        pass
    return None


def press_power():
    """KEY_POWER through a temporary uinput device (as devices/tetris/tests/shotkey.py)."""
    UI_SET_EVBIT, UI_SET_KEYBIT, UI_DEV_CREATE, UI_DEV_DESTROY = 0x40045564, 0x40045565, 0x5501, 0x5502
    fd = os.open("/dev/uinput", os.O_WRONLY | os.O_NONBLOCK)
    try:
        fcntl.ioctl(fd, UI_SET_EVBIT, 1)
        fcntl.ioctl(fd, UI_SET_KEYBIT, 116)
        os.write(fd, b"tetris-sleeptest".ljust(80, b"\0") + struct.pack("<HHHHi", 6, 1, 1, 1, 0) + b"\0" * 1024)
        fcntl.ioctl(fd, UI_DEV_CREATE)
        time.sleep(0.6)
        ev = lambda t, c, v: os.write(fd, struct.pack("llHHi", 0, 0, t, c, v))
        ev(1, 116, 1); ev(0, 0, 0); time.sleep(0.1)
        ev(1, 116, 0); ev(0, 0, 0); time.sleep(0.5)
        fcntl.ioctl(fd, UI_DEV_DESTROY)
    finally:
        os.close(fd)


def gpu_errors(since):
    out = subprocess.run(["journalctl", "-b", "--since", f"@{since}", "-o", "cat", "--no-pager"],
                         capture_output=True, text=True).stdout
    return [l[:160] for l in out.splitlines()
            if "ErrorDeviceLost" in l or ("panthor" in l and any(b in l.lower() for b in GPU_BAD))]


def log(msg):
    print(f"sleeptest: {msg}", flush=True)


def main():
    cycles, last_touch, quiet_since, was_on_battery = 0, touches(), time.monotonic(), False
    while True:
        status = read(f"{BATTERY}/status")
        if status != "Discharging":
            if was_on_battery:
                log(f"charger back after {cycles} cycles")
            cycles, was_on_battery = 0, False
            time.sleep(30)
            continue
        was_on_battery = True
        t = touches()
        if t != last_touch:
            last_touch, quiet_since = t, time.monotonic()
        lvl = read(f"{BATTERY}/capacity")
        on = screen_on()
        if not may_sleep(status, int(lvl) if lvl else None, on, time.monotonic() - quiet_since, cycles):
            if on:
                quiet_since = time.monotonic()
            # Keep an alarm set so a sleep Denial starts itself also ends within 15 min.
            subprocess.run(["rtcwake", "-m", "no", "-s", "900"], capture_output=True)
            time.sleep(20)
            continue
        cycles += 1
        secs = random.randint(300, 600)
        t0 = time.time()
        r = subprocess.run(["rtcwake", "-m", "freeze", "-s", str(secs)], capture_output=True, text=True)
        slept = int(time.time() - t0)
        time.sleep(1)
        if r.returncode != 0:
            log(f"cycle {cycles}: rtcwake rc={r.returncode} {r.stderr.strip()[:80]}")
            time.sleep(20)
            continue
        if slept < 60:
            # Wi-Fi's interrupt can end a sleep at once; that wake is not the long sleep this is after.
            cycles -= 1
            time.sleep(20)
            continue
        if screen_on() or touches() != last_touch:
            log(f"cycle {cycles}: slept {slept}/{secs} s, woken by the user; no press")
            last_touch, quiet_since = touches(), time.monotonic()
            continue
        wake = time.time()
        press_power()
        time.sleep(8)
        errs = gpu_errors(int(wake) - 2)
        lit = screen_on()
        user = touches() != last_touch
        if lit and not user:
            press_power()
        last_touch, quiet_since = touches(), time.monotonic()
        log(f"cycle {cycles}: slept {slept}/{secs} s, panel {'on' if lit else 'OFF'} after the press, "
            f"level {lvl} %, GPU {'ERRORS ' + ' | '.join(errs[:3]) if errs else 'ok'}"
            + (", touched: left on" if user else ""))


def selftest():
    assert may_sleep("Discharging", 80, False, 200, 0)
    assert not may_sleep("Not charging", 80, False, 200, 0)
    assert not may_sleep("Discharging", 29, False, 200, 0)
    assert not may_sleep("Discharging", 80, True, 200, 0)
    assert not may_sleep("Discharging", 80, None, 200, 0)
    assert not may_sleep("Discharging", 80, False, 60, 0)
    assert not may_sleep("Discharging", 80, False, 200, 24)
    print("ok")


if __name__ == "__main__":
    selftest() if sys.argv[1:] == ["--selftest"] else main()
