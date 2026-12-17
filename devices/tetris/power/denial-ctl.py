#!/usr/bin/python3 -I
"""Denial control socket (docs/protocol/control-v1.md). denial-ctl.py METHOD [JSON] | rate MILLIHZ"""
import json, os, socket, sys

def call(method, params=None):
    s = socket.socket(socket.AF_UNIX)
    s.connect(os.environ.get("DENIAL_SOCKET") or f"/run/user/{os.getuid()}/denial/control.sock")
    req = {"version": 1, "id": 1, "method": method}
    if params is not None:
        req["params"] = params
    s.sendall((json.dumps(req) + "\n").encode())
    data = b""
    while b := s.recv(65536):
        data += b
    return json.loads(data)

def set_rate(millihz, persistent=False):
    """Every output as outputs.get has it, the built-in panel at this rate."""
    got = call("outputs.get")["result"]
    outs = []
    for o in got["outputs"]:
        if not o["connected"]:
            continue
        m = dict(o["current_mode"]); m.pop("preferred", None)
        if o["name"].startswith("DSI"):
            m["refresh_millihz"] = millihz
        keep = ("name", "enabled", "powered", "x", "y", "scale", "transform", "adaptive_sync")
        outs.append({k: o[k] for k in keep} | {"mode": m})
    return call("outputs.apply", {"serial": got["serial"], "persistent": persistent, "outputs": outs})

if __name__ == "__main__":
    if sys.argv[1] == "rate":
        r = set_rate(int(sys.argv[2]))
        print(r.get("ok"), r.get("error"), [o["current_mode"]["refresh_millihz"] for o in r.get("result", {}).get("outputs", [])])
    else:
        print(json.dumps(call(sys.argv[1], json.loads(sys.argv[2]) if len(sys.argv) > 2 else None))[:1500])
