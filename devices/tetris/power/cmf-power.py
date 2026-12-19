#!/usr/bin/python3 -I
"""Low power mode for Settings → Power (CMF) and its quick tile.

Runs as root (cpufreq and the GPU's devfreq need it). Every few seconds it reads the phone user's
Denial settings (plugins["tetris_power.*"]) and the battery, and while the mode is on:
  - caps the little cores at 1.4 GHz, the big cores at 1.6 GHz and the GPU at 553 MHz;
  - puts the panel at 60 Hz through Denial's control socket, for this session only, and goes back to
    the rate it had when the mode ends (unless the user picked another rate meanwhile).
The mode is on when its switch is, or, with "Turn on automatically", while the phone runs from its
battery at or under that level. Plugging in ends the automatic part.
It also keeps the vibration motor still while Do Not Disturb is on (Settings → Sound (CMF)): hapticd's "builtin"
device is pointed at a folder of plain files and hapticd restarted, so every vibration anyone asks hapticd for goes
nowhere (callers still get an answer); afterwards /etc/hapticd/config.json is put back. The motor's own gain is no
use: hapticd writes it on every play. The alarm (tetris-clock-helper) drives the motor directly and still vibrates.

  cmf-power.py            run
  cmf-power.py --selftest check the decision logic
"""
import json, os, pwd, subprocess, sys, time

CPU = {"/sys/devices/system/cpu/cpufreq/policy0": 1400000, "/sys/devices/system/cpu/cpufreq/policy4": 1600000}
GPU = "/sys/class/devfreq/13000000.gpu"
GPU_CAP = 553000000
BATTERY = "/sys/class/power_supply/cmf-battery"
LOW_HZ = 60000
CTL = "/usr/local/lib/cmf-power/denial-ctl.py"
SAVED_HZ = "/run/cmf-power.hz"  # the rate to go back to, kept across restarts of this service
HAPTICD = "/etc/hapticd/config.json"
HAPTICD_SAVED = "/etc/hapticd/config.json.cmf-unmuted"  # the user's file while muted; survives a reboot
NOVIBRATOR = "/run/cmf-power/novibrator"

# The same defaults as the options in tetris_lock.dart.
DEFAULTS = {"tetris_power.on": False, "tetris_power.auto": "off", "tetris_power.refresh": True, "tetris_power.cpu": True,
            "tetris_sound.silent_vibration": True}


def wanted(opts, capacity, discharging):
    """Whether low power mode is on, from the options and the battery."""
    if opts["tetris_power.on"]:
        return True
    auto = opts["tetris_power.auto"]
    return auto != "off" and discharging and capacity is not None and capacity <= int(auto)


def read(path, default=None):
    try:
        with open(path) as f:
            return f.read().strip()
    except OSError:
        return default


def write(path, value):
    try:
        with open(path, "w") as f:
            f.write(str(value))
    except OSError as e:
        print(f"cmf-power: {path}: {e.strerror}", file=sys.stderr)


def session_user():
    """The user whose Denial owns a control socket, or None."""
    for uid in sorted(os.listdir("/run/user")):
        if os.path.exists(f"/run/user/{uid}/denial/control.sock"):
            try:
                return pwd.getpwuid(int(uid))
            except (KeyError, ValueError):
                pass
    return None


def options(user):
    opts = dict(DEFAULTS, dnd=False)
    try:
        with open(os.path.join(user.pw_dir, ".config/denial/settings.json")) as f:
            settings = json.load(f)
        plugins = settings.get("plugins", {})
        opts["dnd"] = settings.get("notifications", {}).get("doNotDisturb") is True
    except (OSError, ValueError, AttributeError):
        return opts
    for key, default in DEFAULTS.items():
        value = plugins.get(key)
        if isinstance(value, type(default)):
            opts[key] = value
    return opts


def ctl(user, *args):
    """denial-ctl.py as the session user; its output, or None."""
    env = {"XDG_RUNTIME_DIR": f"/run/user/{user.pw_uid}", "HOME": user.pw_dir, "PATH": "/usr/bin"}
    try:
        r = subprocess.run(["runuser", "-u", user.pw_name, "--", "/usr/bin/python3", "-I", CTL, *args],
                           env=env, capture_output=True, text=True, timeout=20)
    except subprocess.TimeoutExpired:
        return None
    return r.stdout if r.returncode == 0 else None


def panel_rate(user):
    out = ctl(user, "outputs.get")
    try:
        for o in json.loads(out)["result"]["outputs"]:
            if o["name"].startswith("DSI") and o["enabled"]:
                return o["current_mode"]["refresh_millihz"]
    except (TypeError, ValueError, KeyError):
        pass
    return None


def limits(on, cpu):
    for policy, cap in CPU.items():
        top = read(f"{policy}/cpuinfo_max_freq")
        if top:
            write(f"{policy}/scaling_max_freq", cap if on and cpu else top)
    top = read(f"{GPU}/available_frequencies", "").split()
    if top:
        write(f"{GPU}/max_freq", GPU_CAP if on and cpu else max(map(int, top)))


def muted_config():
    return json.dumps({"default_device": "builtin", "devices": [
        {"id": "builtin", "backend": "sysfs", "path": NOVIBRATOR, "gain": "gain", "gain_max": 127}]})


def vibration(mute):
    """Point hapticd at NOVIBRATOR while muted, at the real motor otherwise; restart it on a change."""
    muted = os.path.exists(HAPTICD_SAVED)
    created = False  # after a reboot while muted: hapticd started before the folder was back
    if mute:
        created = not os.path.isdir(NOVIBRATOR)
        os.makedirs(NOVIBRATOR, exist_ok=True)
        for f in ("duration", "activate", "gain"):
            if not os.path.exists(f"{NOVIBRATOR}/{f}"):
                write(f"{NOVIBRATOR}/{f}", 0)
    if mute == muted and not created and not (mute and read(HAPTICD) != muted_config()):
        return
    if mute:
        if not muted:
            os.replace(HAPTICD, HAPTICD_SAVED) if os.path.exists(HAPTICD) else write(HAPTICD_SAVED, "{}")
        write(HAPTICD, muted_config())
    else:
        os.replace(HAPTICD_SAVED, HAPTICD)
    subprocess.run(["systemctl", "restart", "hapticd.service"], check=False)
    print(f"cmf-power: vibration {'muted' if mute else 'back'}", flush=True)


def main():
    active = False
    saved = read(SAVED_HZ)
    before_hz = int(saved) if saved and saved.isdigit() else None  # the rate before the mode
    applied = None
    while True:
        user = session_user()
        opts = options(user) if user else dict(DEFAULTS)
        cap = read(f"{BATTERY}/capacity")
        on = wanted(opts, int(cap) if cap else None, read(f"{BATTERY}/status") == "Discharging")
        vibration(opts.get("dnd", False) and opts["tetris_sound.silent_vibration"])
        state = (on, opts["tetris_power.cpu"])
        if state != applied:
            limits(*state)
            applied = state
        if user:
            if on and opts["tetris_power.refresh"] and before_hz is None:
                rate = panel_rate(user)
                # Remembered even at 60 Hz already, so this asks Denial once, not every 5 s.
                if rate and (rate == LOW_HZ or ctl(user, "rate", str(LOW_HZ))):
                    before_hz = rate
                    write(SAVED_HZ, rate)
            elif before_hz is not None and not (on and opts["tetris_power.refresh"]):
                if before_hz != LOW_HZ and panel_rate(user) == LOW_HZ:
                    ctl(user, "rate", str(before_hz))
                before_hz = None
                try:
                    os.unlink(SAVED_HZ)
                except OSError:
                    pass
        if on != active:
            print(f"cmf-power: low power mode {'on' if on else 'off'}", flush=True)
            active = on
        time.sleep(5)


def selftest():
    o = dict(DEFAULTS)
    assert o["tetris_sound.silent_vibration"]
    assert not wanted(o, 10, True)
    assert wanted(o | {"tetris_power.on": True}, 90, False)
    a = o | {"tetris_power.auto": "20"}
    assert wanted(a, 20, True) and wanted(a, 5, True)
    assert not wanted(a, 21, True) and not wanted(a, 5, False) and not wanted(a, None, True)
    print("ok")


if __name__ == "__main__":
    selftest() if sys.argv[1:] == ["--selftest"] else main()
