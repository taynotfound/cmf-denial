# home.py: lay out Denial's home for the cmf look: the clock, two rows (folders, then daily apps)
# and the dock. Run as the user while Denial is stopped: Denial reads
# ~/.config/denia-home/layout.json when it starts, and puts any app the layout misses after it.
# Android apps are named by package; Droidloom names their entries by hash.
import glob, json, os, re

H = os.path.expanduser("~")
A = os.path.join(H, ".local/share/applications")
OUT = os.path.join(H, ".config/denia-home/layout.json")


def app(name):
    if name.endswith(".desktop"):
        return "app:" + name
    for f in glob.glob(os.path.join(A, "droidloom-*.desktop")):
        if re.search(f"^X-Droidloom-Package={re.escape(name)}$", open(f).read(), re.M):
            return "app:" + os.path.basename(f)
    return None  # not installed


def folder(key, name, names):
    apps = [a for a in map(app, names) if a]
    return {"id": "folder:" + key, "name": name, "apps": apps} if len(apps) > 1 else (apps or [None])[0]


# 4 columns; the clock takes rows 0-3 and its dot face centres in them, not hung under the status bar.
slots = [{"id": "widget:clock", "colSpan": 4, "rowSpan": 4}] + [None] * 15
slots += [
    folder("chats", "Chats", ["com.whatsapp", "org.telegram.messenger", "org.thoughtcrime.securesms",
                              "org.denialwm.Messages.desktop", "org.denialwm.Calls.desktop"]),
    folder("media", "Media", ["app.morphe.android.youtube", "app.morphe.android.apps.youtube.music",
                              "io.bassi.Amberol.desktop"]),
    folder("money", "Money", ["de.commerzbanking.mobil", "com.commerzbank.photoTAN",
                              "com.dkbcodefactory.banking", "com.bunq.android"]),
    folder("stores", "Stores", ["com.aurora.store", "com.android.vending", "app.morphe.manager"]),
    app("org.mozilla.firefox"), app("org.fossify.calendar"), app("com.x8bit.bitwarden"),
    folder("system", "System", ["org.denialwm.Settings.desktop", "org.gnome.Nautilus.desktop",
                                "at.bitfire.davdroid", "org.denialwm.Sensors.desktop",
                                "com.android.settings", "com.android.documentsui", "app.revanced.android.gms"]),
    # The dock: the bottom row, shown on every page (the user's pick).
    app("com.zhiliaoapp.musically"), app("org.denialwm.Camera.desktop"), app("kitty.desktop"), app("app.revenge") or app("com.discord"),
]
assert len(slots) == 28, len(slots)
old = json.load(open(OUT)) if os.path.exists(OUT) else {}
os.makedirs(os.path.dirname(OUT), exist_ok=True)
# No landscape layout: Denial reflows this one when the phone turns.
new = {"version": 5, "portrait": slots, "pages": {"portrait": 1},
       "drawer": old.get("drawer", True), "sharedBottomRow": old.get("sharedBottomRow", True)}
open(OUT + ".tmp", "w").write(json.dumps(new) + "\n")
os.replace(OUT + ".tmp", OUT)
print("home:", sum(1 for s in slots if s), "slots")
