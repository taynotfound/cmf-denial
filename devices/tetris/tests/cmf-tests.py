#!/usr/bin/python3 -I
"""Starts and stops the tests that Settings → Tests (CMF) switches on and off."""
import json, os, subprocess

TESTS = {"tetris_tests.gps": "cmf-gps-test.service"}
try:
    plugins = json.load(open(os.path.expanduser("~/.config/denial/settings.json"))).get("plugins", {})
except (OSError, ValueError):
    plugins = {}
for key, unit in TESTS.items():
    want = plugins.get(key) is True
    active = subprocess.run(["systemctl", "--user", "is-active", "-q", unit]).returncode == 0
    if want != active:
        subprocess.run(["systemctl", "--user", "start" if want else "stop", unit])
