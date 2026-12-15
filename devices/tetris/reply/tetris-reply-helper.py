#!/usr/bin/python3 -I
"""Root helper between the shell and the quick-reply app inside Droidloom (dev.tetris.reply).

- Copies the app's list of notifications that take a reply to /run/user/1000/tetris-reply/replyable.json.
- Listens on /run/user/1000/tetris-reply/sock (owner tay, 0600). One JSON line per connection:
  {"key": ..., "text": ...} answers that notification; {"test": true} posts a test notification.
  {"ringer": "NORMAL"|"VIBRATE"|"SILENT"} sets Android's ringer mode; {"volume": [STREAM, 0..1]} sets an
  Android stream (0 call, 2 ring, 4 alarm, 5 notification) to that share of its maximum.
  The reply line is "ok" or "fail CODE".
"""
import json, os, socketserver, subprocess, threading, time

UID = 1000
RUN = f"/run/user/{UID}/tetris-reply"
APP_FILE = "data/user/0/dev.tetris.reply/files/replyable.json"
RECEIVER = "dev.tetris.reply/.ReplyReceiver"


def system_server():
    for pid in os.listdir("/proc"):
        if pid.isdigit():
            try:
                with open(f"/proc/{pid}/comm") as f:
                    if f.read().strip() == "system_server":
                        return pid
            except OSError:
                pass
    return None


def broadcast(*extras):
    sp = system_server()
    if sp is None:
        return "fail no-android"
    # No shell: the text goes to am as one argument.
    r = subprocess.run(["/usr/bin/nsenter", "-t", sp, "-a", "/system/bin/am", "broadcast", "--user", "0", "-n", RECEIVER, *extras],
                       env={"PATH": "/system/bin"}, capture_output=True, text=True, timeout=15)
    for line in r.stdout.splitlines():
        if "result=" in line:
            code = line.split("result=")[1].split(",")[0].strip()
            return "ok" if code in ("1", "0") else f"fail {code}"
    return "fail am"


def android_cmd(*args):
    sp = system_server()
    if sp is None:
        return None
    r = subprocess.run(["/usr/bin/nsenter", "-t", sp, "-a", "/system/bin/cmd", *args],
                       env={"PATH": "/system/bin"}, capture_output=True, text=True, timeout=15)
    return r.stdout if r.returncode == 0 else None


def set_volume(stream, share):
    out = android_cmd("audio", "get-max-volume", str(stream))
    tail = (out or "").rsplit("->", 1)[-1].strip()  # "AudioManager.getStreamMaxVolume(5) -> 7"
    if not tail.isdigit():
        return "fail android"
    index = round(share * int(tail))
    return "ok" if android_cmd("audio", "set-volume", str(stream), str(index)) is not None else "fail android"


def valid(s, limit):
    return isinstance(s, str) and 0 < len(s) <= limit and "\0" not in s


class Handler(socketserver.StreamRequestHandler):
    def handle(self):
        try:
            req = json.loads(self.rfile.readline(8192))
            if req.get("test") is True:
                out = broadcast("--ez", "test", "true")
            elif req.get("ringer") in ("NORMAL", "VIBRATE", "SILENT"):
                out = "ok" if android_cmd("audio", "set-ringer-mode", req["ringer"]) is not None else "fail android"
            elif (isinstance(req.get("volume"), list) and len(req["volume"]) == 2 and req["volume"][0] in (0, 2, 4, 5)
                  and isinstance(req["volume"][1], (int, float)) and 0 <= req["volume"][1] <= 1):
                out = set_volume(req["volume"][0], float(req["volume"][1]))
            elif valid(req.get("key"), 400) and valid(req.get("text"), 2000):
                out = broadcast("--es", "key", req["key"], "--es", "text", req["text"])
            else:
                out = "fail request"
        except Exception as e:  # noqa: BLE001 - one bad request must not stop the helper
            out = f"fail {type(e).__name__}"
        print("reply request:", out, flush=True)  # the text itself stays out of the journal
        self.wfile.write((out + "\n").encode())


def sync():
    last = None
    while True:
        sp = system_server()
        data = b"[]"
        if sp:
            try:
                with open(f"/proc/{sp}/root/{APP_FILE}", "rb") as f:
                    data = f.read(1 << 20)
            except OSError:
                pass
        if data != last and os.path.isdir(RUN):
            tmp = f"{RUN}/replyable.json.tmp"
            with open(tmp, "wb") as f:
                f.write(data)
            os.chown(tmp, UID, UID)
            os.replace(tmp, f"{RUN}/replyable.json")
            last = data
        time.sleep(1)


if __name__ == "__main__":
    while not os.path.isdir(f"/run/user/{UID}"):
        time.sleep(2)
    os.makedirs(RUN, exist_ok=True)
    os.chown(RUN, UID, UID)
    os.chmod(RUN, 0o700)
    sock = f"{RUN}/sock"
    if os.path.exists(sock):
        os.unlink(sock)
    server = socketserver.ThreadingUnixStreamServer(sock, Handler)
    os.chown(sock, UID, UID)
    os.chmod(sock, 0o600)
    threading.Thread(target=sync, daemon=True).start()
    server.serve_forever()
