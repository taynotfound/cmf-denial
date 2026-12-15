#!/usr/bin/python3 -I
"""Alarms for the Clock app (root): wakes the phone from suspend and rings.

Alarms live in ~tay/.config/tetris-clock/alarms.json, written by the Clock app:
  {"snooze": 10, "alarms": [{"id": "...", "hour": 7, "minute": 0, "days": [0, 1, 2, 3, 4],
                             "enabled": true, "label": ""}]}
days: 0 is Monday; none means once (switched off when it rings).
sound: "dots", "rise", "bells", "classic", "gentle", or the tunes "sunrise", "groove", "chip" (ours), or "own:FILE", a file in ~tay/Music/Alarms.

The next alarm is armed on a CLOCK_REALTIME_ALARM timer, which wakes the phone from
suspend. While one rings: sleep is inhibited, the screen is woken, the alarm sound loops
at the Alarm volume (Denial setting tetris_vol.alarm; the speaker itself is turned up to it and
back afterwards, so an alarm is loud even with the media volume low), the vibrator pulses, and
/run/user/1000/tetris-clock/ringing.json tells the shell to show Stop and Snooze.
Socket /run/user/1000/tetris-clock/sock (tay only), one JSON line, answers "ok":
  {"stop": true} | {"snooze": true} | {"reload": true} | {"test": SECONDS}
  {"timer": SECONDS, "sound": ...} starts the Clock app's timer (one at a time), {"timer_cancel": true} drops it;
  /run/user/1000/tetris-clock/timer.json {"at": EPOCH} says when it ends, so the app shows it after a restart.
"""
import datetime, fcntl, json, os, pwd, select, socket, struct, subprocess, threading, time

USER = "tay"
PW = pwd.getpwnam(USER)
RUN = f"/run/user/{PW.pw_uid}/tetris-clock"
ALARMS = f"{PW.pw_dir}/.config/tetris-clock/alarms.json"
SETTINGS = f"{PW.pw_dir}/.config/denial/settings.json"
SOUNDS = f"{PW.pw_dir}/.local/share/tetris-rice/sounds"
OWN_SOUNDS = f"{PW.pw_dir}/Music/Alarms"
TAY_ENV = {"XDG_RUNTIME_DIR": f"/run/user/{PW.pw_uid}", "PATH": "/usr/bin"}
VIBRATOR = "/sys/class/leds/vibrator"
CLOCK_REALTIME_ALARM = 8
RING_LIMIT = 10 * 60


def load():
    try:
        with open(ALARMS) as f:
            data = json.load(f)
        return data if isinstance(data, dict) and isinstance(data.get("alarms"), list) else {"alarms": []}
    except (OSError, ValueError):
        return {"alarms": []}


def save(data):
    tmp = ALARMS + ".tmp"
    with open(tmp, "w") as f:
        json.dump(data, f, indent=1)
    os.chown(tmp, PW.pw_uid, PW.pw_gid)
    os.replace(tmp, ALARMS)


def next_time(alarm, after):
    """The first moment after `after` this alarm rings, or None when it is off or broken."""
    try:
        if not alarm.get("enabled"):
            return None
        hour, minute = int(alarm["hour"]), int(alarm["minute"])
        days = [int(d) for d in alarm.get("days") or []]
    except (KeyError, TypeError, ValueError):
        return None
    for ahead in range(8):
        day = (after + datetime.timedelta(days=ahead)).date()
        at = datetime.datetime.combine(day, datetime.time(hour % 24, minute % 60)).astimezone()
        if at > after and (not days or day.weekday() in days):
            return at
    return None


def alarm_volume():
    try:
        with open(SETTINGS) as f:
            value = json.load(f).get("plugins", {}).get("tetris_vol.alarm", 90)
        return max(0.05, min(1.0, float(value) / 100))
    except (OSError, ValueError, TypeError, AttributeError):
        return 0.9


def sound_file(choice):
    """The file for an alarm's sound choice; ours when the choice is unknown or the file is gone."""
    if isinstance(choice, str) and choice.startswith("own:"):
        name = os.path.basename(choice[4:])  # a name only, never a path
        path = os.path.join(OWN_SOUNDS, name)
        if name and os.path.isfile(path):
            return path
    elif isinstance(choice, str) and choice.isalpha() and os.path.isfile(f"{SOUNDS}/alarm-{choice}.wav"):
        return f"{SOUNDS}/alarm-{choice}.wav"
    return f"{SOUNDS}/alarm-dots.wav"


def wpctl(*args):
    r = subprocess.run(["runuser", "-u", USER, "--", "wpctl", *args], env=TAY_ENV,
                       capture_output=True, text=True, timeout=5)
    return r.stdout if r.returncode == 0 else None


def press_power():
    """Wakes a blanked screen with one KEY_POWER press through a temporary uinput device."""
    ui_set_evbit, ui_set_keybit, ui_dev_create, ui_dev_destroy = 0x40045564, 0x40045565, 0x5501, 0x5502
    fd = os.open("/dev/uinput", os.O_WRONLY | os.O_NONBLOCK)
    try:
        fcntl.ioctl(fd, ui_set_evbit, 1)
        fcntl.ioctl(fd, ui_set_keybit, 116)
        os.write(fd, b"tetris-clock".ljust(80, b"\0") + struct.pack("<HHHHi", 6, 1, 1, 1, 0) + b"\0" * (4 * 64 * 4))
        fcntl.ioctl(fd, ui_dev_create)
        time.sleep(1.0)

        def ev(t, c, v):
            os.write(fd, struct.pack("llHHi", 0, 0, t, c, v))
        ev(1, 116, 1); ev(0, 0, 0); time.sleep(0.1); ev(1, 116, 0); ev(0, 0, 0)
        time.sleep(0.5)
        fcntl.ioctl(fd, ui_dev_destroy)
    finally:
        os.close(fd)


def wake_screen():
    try:
        with open("/sys/class/drm/card0-DSI-1/dpms") as f:
            if f.read().strip() == "On":
                return
        press_power()
    except OSError as e:
        print("wake screen:", e, flush=True)


class Ring:
    """One ringing alarm: sound, vibration, sleep inhibitor and the shell's ringing file."""

    def __init__(self, alarm):
        self.stopped = threading.Event()
        self.started = time.monotonic()
        self.sound = sound_file(alarm.get("sound"))
        # "Volume: 0.10 [MUTED]": put back when it stops.
        before = (wpctl("get-volume", "@DEFAULT_AUDIO_SINK@") or "").split()
        self.speaker = (before[1], "[MUTED]" in before) if len(before) >= 2 else None
        self.inhibit = subprocess.Popen(["systemd-inhibit", "--what=sleep:idle", "--who=Clock", "--why=Alarm",
                                         "--mode=block", "sleep", str(RING_LIMIT + 60)])
        info = {"id": alarm.get("id", ""), "label": alarm.get("label", ""),
                "hour": alarm.get("hour", 0), "minute": alarm.get("minute", 0), "since": int(time.time())}
        os.makedirs(RUN, exist_ok=True)
        tmp = f"{RUN}/ringing.json.tmp"
        with open(tmp, "w") as f:
            json.dump(info, f)
        os.chown(tmp, PW.pw_uid, PW.pw_gid)
        os.replace(tmp, f"{RUN}/ringing.json")
        threading.Thread(target=wake_screen, daemon=True).start()
        threading.Thread(target=self._sound, daemon=True).start()
        threading.Thread(target=self._vibrate, daemon=True).start()

    def _sound(self):
        while not self.stopped.is_set():
            # Set each round, so the Alarm slider works while it rings.
            wpctl("set-mute", "@DEFAULT_AUDIO_SINK@", "0")
            wpctl("set-volume", "@DEFAULT_AUDIO_SINK@", f"{alarm_volume():.2f}")
            p = subprocess.Popen(["runuser", "-u", USER, "--", "pw-play", "--media-role", "Alarm", self.sound],
                                 env=TAY_ENV)
            while p.poll() is None:
                if self.stopped.wait(0.2):
                    p.terminate()
            self.stopped.wait(0.4)

    def _vibrate(self):
        while not self.stopped.is_set():
            try:
                with open(f"{VIBRATOR}/duration", "w") as f:
                    f.write("700")
                with open(f"{VIBRATOR}/activate", "w") as f:
                    f.write("1")
            except OSError:
                return
            self.stopped.wait(1.6)

    def stop(self):
        self.stopped.set()
        self.inhibit.terminate()
        if self.speaker:
            time.sleep(0.3)  # after the last pw-play ends
            wpctl("set-volume", "@DEFAULT_AUDIO_SINK@", self.speaker[0])
            wpctl("set-mute", "@DEFAULT_AUDIO_SINK@", "1" if self.speaker[1] else "0")
        try:
            os.unlink(f"{RUN}/ringing.json")
        except FileNotFoundError:
            pass



def write_timer(at):
    """timer.json for the Clock app: when the running timer ends, or no file while none runs."""
    path = f"{RUN}/timer.json"
    if at is None:
        try:
            os.remove(path)
        except FileNotFoundError:
            pass
        return
    os.makedirs(RUN, exist_ok=True)
    with open(path + ".tmp", "w") as f:
        json.dump({"at": at.timestamp()}, f)
    os.replace(path + ".tmp", path)

def main():
    os.makedirs(RUN, exist_ok=True)
    os.chown(RUN, PW.pw_uid, PW.pw_gid)
    for stale in ("sock", "ringing.json"):
        try:
            os.unlink(f"{RUN}/{stale}")
        except FileNotFoundError:
            pass
    server = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    server.bind(f"{RUN}/sock")
    os.chown(f"{RUN}/sock", PW.pw_uid, PW.pw_gid)
    os.chmod(f"{RUN}/sock", 0o600)
    server.listen(4)
    write_timer(None)  # a timer does not outlive the helper
    timer = os.timerfd_create(CLOCK_REALTIME_ALARM, flags=os.TFD_NONBLOCK | os.TFD_CLOEXEC)

    ring = None
    snooze_until = None
    test_at = None
    test_sound = None
    timer_at = None
    timer_sound = None
    last_fired = None  # (alarm id, minute) already rung, so a minute rings once
    seen_mtime = -1  # plans on the first round
    target = None  # (when, alarm)

    def plan():
        nonlocal target
        now = datetime.datetime.now().astimezone()
        data = load()
        best = None
        for alarm in data["alarms"]:
            at = next_time(alarm, now - datetime.timedelta(seconds=1))
            if at and (alarm.get("id"), at.strftime("%Y%m%d%H%M")) == last_fired:
                at = next_time(alarm, at)
            if at and (best is None or at < best[0]):
                best = (at, alarm)
        for extra, alarm in ((snooze_until, {"id": "snooze", "label": "Snoozed"}),
                             (test_at, {"id": "test", "label": "Test alarm", "sound": test_sound}),
                             (timer_at, {"id": "timer", "label": "Timer", "sound": timer_sound})):
            if extra and (best is None or extra < best[0]):
                best = (extra, alarm)
        target = best
        when = best[0].timestamp() if best else 0
        os.timerfd_settime(timer, flags=os.TFD_TIMER_ABSTIME, initial=max(when, 0))
        print("next alarm:", best[0].isoformat() if best else "none", flush=True)

    while True:
        try:
            mtime = os.stat(ALARMS).st_mtime_ns
        except OSError:
            mtime = None
        if mtime != seen_mtime:
            seen_mtime = mtime
            plan()
        if ring and time.monotonic() - ring.started > RING_LIMIT:
            ring.stop()
            ring = None
        ready, _, _ = select.select([server, timer], [], [], 2)
        if timer in ready:
            try:
                os.read(timer, 8)
            except BlockingIOError:
                pass
            now = datetime.datetime.now().astimezone()
            if target and target[0] <= now + datetime.timedelta(seconds=1):
                at, alarm = target
                if alarm.get("id") == "snooze":
                    snooze_until = None
                elif alarm.get("id") == "test":
                    test_at = None
                elif alarm.get("id") == "timer":
                    timer_at = None
                    write_timer(None)
                else:
                    last_fired = (alarm.get("id"), at.strftime("%Y%m%d%H%M"))
                    if not alarm.get("days"):
                        data = load()
                        for a in data["alarms"]:
                            if a.get("id") == alarm.get("id"):
                                a["enabled"] = False
                        save(data)
                        seen_mtime = os.stat(ALARMS).st_mtime_ns
                if ring:
                    ring.stop()
                print("ringing:", alarm.get("id"), flush=True)
                ring = Ring(alarm)
            plan()
        if server in ready:
            conn, _ = server.accept()
            with conn:
                conn.settimeout(2)
                try:
                    req = json.loads(conn.makefile().readline() or "{}")
                except (OSError, ValueError):
                    req = {}
                if not isinstance(req, dict):
                    req = {}
                out = "ok"
                if req.get("stop"):
                    # Stop also drops a pending snooze.
                    snooze_until = None
                    if ring:
                        ring.stop()
                        ring = None
                elif req.get("snooze") and ring:
                    ring.stop()
                    ring = None
                    minutes = load().get("snooze", 10)
                    minutes = minutes if isinstance(minutes, int) and 1 <= minutes <= 60 else 10
                    snooze_until = datetime.datetime.now().astimezone() + datetime.timedelta(minutes=minutes)
                elif isinstance(req.get("test"), int) and 1 <= req["test"] <= 3600:
                    test_at = datetime.datetime.now().astimezone() + datetime.timedelta(seconds=req["test"])
                    test_sound = req.get("sound")
                elif isinstance(req.get("timer"), int) and 1 <= req["timer"] <= 86400:
                    timer_at = datetime.datetime.now().astimezone() + datetime.timedelta(seconds=req["timer"])
                    timer_sound = req.get("sound")
                    write_timer(timer_at)
                elif req.get("timer_cancel"):
                    timer_at = None
                    write_timer(None)
                elif not req.get("reload"):
                    out = "fail"
                print("request:", ",".join(sorted(req)), out, flush=True)
                plan()
                try:
                    conn.sendall((out + "\n").encode())
                except OSError:
                    pass


if __name__ == "__main__":
    main()
