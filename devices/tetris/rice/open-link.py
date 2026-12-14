# open-link.py URL: open a web link in Firefox for Android. droidloomctl takes only app links,
# so this raises Firefox with it (starting Droidloom if needed), then sends the link as a VIEW
# intent through Droidloom's adb server.
import shlex, subprocess, sys

url = sys.argv[1] if len(sys.argv) > 1 else ""
if not url.startswith(("http://", "https://")):
    sys.exit(f"open-link: not a web link: {url!r}")
subprocess.run(["droidloomctl", "launch", "org.mozilla.firefox"], check=True, stdout=subprocess.DEVNULL)
subprocess.run(["adb", "shell", "am start -a android.intent.action.VIEW -p org.mozilla.firefox -d " + shlex.quote(url)],
               check=True, stdout=subprocess.DEVNULL)
