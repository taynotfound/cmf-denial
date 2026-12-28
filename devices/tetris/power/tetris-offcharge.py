#!/usr/bin/env python3
"""Charging while off.

A power-off with the charger plugged in does not stay off: the PMIC starts the phone again and LK boots Linux in
its charger mode, without loading the modem (cmf-md-resources: "missing inherited MD power ACK"). Denial then comes
up with no modem, and Wi-Fi and Bluetooth, which share the modem's memory, fail too (PORTING 2026-12-19).

At boot (--boot): if the charger is online and the modem resources did not bind, this is that boot. Denial and the
modem services are stopped and the screen stays dark, so the phone looks off while it charges. Then (--loop):
- Power held 1 s: reboot; LK boots normally and loads the modem.
- Charger unplugged: power off; the RTC clears PWREN (perpetua 0042), so it stays off.
"""
import glob, os, select, struct, subprocess, sys, time

MD = "/sys/bus/platform/drivers/cmf-md-resources"
# Linux 7.4 builds: upstream's MT6375 charger is the USB input; 7.3 builds: ours
USB = next((p for p in ("/sys/class/power_supply/mt6375-charger/online",
                        "/sys/class/power_supply/cmf-usb-input/online") if os.path.exists(p)),
           "/sys/class/power_supply/cmf-usb-input/online")
KEY_POWER, EV_KEY = 116, 1
EVENT = struct.Struct("llHHi")
STOP = ["denial.service", "tetris-modem.service", "tetris-speechd.service", "ModemManager.service"]


def read(path, default=""):
    try:
        with open(path) as f:
            return f.read().strip()
    except OSError:
        return default


def modem_bound():
    return any(os.path.islink(p) for p in glob.glob(MD + "/*modem-resources"))


def md_refused():
    """The kernel's own word that LK handed over no modem (a charger-mode boot)."""
    r = subprocess.run(["journalctl", "-k", "-b", "-o", "cat", "-g", "missing inherited MD power ACK"],
                       capture_output=True, text=True)
    return "missing inherited MD power ACK" in r.stdout


def charger_boot(online, bound, refused):
    # All three: a normal boot whose modem driver is merely late must never go dark.
    return online == "1" and not bound and refused


def log(msg):
    print(f"offcharge: {msg}", flush=True)


def power_key():
    for name in glob.glob("/sys/class/input/input*/name"):
        if read(name) == "MT6363 PMIC keys":
            ev = glob.glob(os.path.dirname(name) + "/event*")
            if ev:
                return "/dev/input/" + os.path.basename(ev[0])
    return None


def dark():
    for b in glob.glob("/sys/class/backlight/*/brightness"):
        try:
            open(b, "w").write("0")
        except OSError:
            pass
    try:
        open("/sys/class/graphics/fb0/blank", "w").write("1")
    except OSError:
        pass


def boot():
    for _ in range(30):  # the modem driver is a module: wait for it to bind or to refuse
        bound, refused = modem_bound(), md_refused()
        if bound or refused:
            break
        time.sleep(1)
    if not charger_boot(read(USB), bound, refused):
        return 0
    log("charger boot (charger online, no modem from LK): staying dark until Power or unplug")
    subprocess.run(["systemctl", "mask", "--runtime", "--no-block", "--now", *STOP], check=False)
    subprocess.run(["systemd-run", "--unit=tetris-offcharge-loop", "--quiet",
                    "/usr/bin/python3", "-I", os.path.abspath(__file__), "--loop"], check=False)
    return 0


def loop():
    dark()
    dev = power_key()
    fd = os.open(dev, os.O_RDONLY | os.O_NONBLOCK) if dev else None
    down, gone = None, 0
    while True:
        r = select.select([fd], [], [], 2)[0] if fd is not None else (time.sleep(2) or [])
        if r:
            data = os.read(fd, EVENT.size * 64)
            for i in range(0, len(data) - EVENT.size + 1, EVENT.size):
                _, _, t, c, v = EVENT.unpack_from(data, i)
                if t == EV_KEY and c == KEY_POWER:
                    down = time.monotonic() if v else None
        if down is not None and time.monotonic() - down >= 1:
            log("Power held: rebooting")
            subprocess.run(["systemctl", "reboot"])
            return
        gone = gone + 1 if read(USB) == "0" else 0
        if gone >= 2:
            log("charger unplugged: powering off")
            subprocess.run(["systemctl", "poweroff"])
            return
        dark()


def selftest():
    assert charger_boot("1", False, True)
    assert not charger_boot("1", True, True)
    assert not charger_boot("1", False, False)
    assert not charger_boot("0", False, True)
    assert not charger_boot("", False, True)
    return 0


if __name__ == "__main__":
    arg = sys.argv[1] if len(sys.argv) > 1 else ""
    sys.exit({"--boot": boot, "--loop": loop, "--selftest": selftest}.get(arg, selftest)() or 0)
