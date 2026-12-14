#!/bin/sh
# rice.sh cmf|off: black and orange look for Denial (live and still wallpaper, accent,
# lock clock, app icons, GTK, kitty, Android palette). "off" puts back what was there.
# Run as root on the phone, after tetris-dots/build.sh.
set -e
look=$1; H=/home/tay; R=$H/.local/share/tetris-rice; S=$H/.config/denial/settings.json
A=$H/.local/share/applications
case $look in cmf|off) ;; *) echo "usage: rice.sh cmf|off"; exit 1;; esac
[ -f /root/settings.json.pre-rice ] || cp -p $S /root/settings.json.pre-rice
as_tay() { runuser -u tay -- env XDG_RUNTIME_DIR=/run/user/1000 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus "$@"; }

# Denial: accent, dark scheme, lock clock. deniald reloads the file on its own.
as_tay python3 - "$S" "$look" <<'PY'
import json, os, sys
p, look = sys.argv[1], sys.argv[2]
d = json.load(open(p)); a = d.setdefault("appearance", {}); l = d.setdefault("lockScreen", {})
if look == "cmf":
    a.update(accentSource="custom", customAccentColor=0xFFFF6A1A, colorSchemePreference="preferDark",
             pauseLiveWallpaperUnderApps=True)
    l.update(clockStyle="mono", dimAmount=0.1)
else:
    a.update(accentSource="custom", customAccentColor=4291869951, colorSchemePreference="preferDark")
    a.pop("pauseLiveWallpaperUnderApps", None)
    l.update(clockStyle="classic", dimAmount=0.24)
t = p + ".tmp"; json.dump(d, open(t, "w"), indent=2); os.replace(t, p)
PY

# Still wallpaper (the live one draws over it; this is its fallback and the lock screen's).
W=$H/.local/state/denial/wallpaper
case $look in
cmf) echo "file:$H/Pictures/Wallpapers/tetris-dots.png" > $W.tmp ;;
off) echo "asset:packages/denial_flutter_sdk/assets/wallpapers/trails-h-accent-9-dark.png" > $W.tmp ;;
esac
mv $W.tmp $W

# Icons. System apps: a copy of the desktop entry with an absolute Icon path (the
# launcher caches icons by path). Droidloom's own entries are edited in place.
for f in $R/cmf/*.png; do
    n=$(basename "$f" .png)
    for d in $(grep -l "^Icon=$n\$" /usr/share/applications/*.desktop 2>/dev/null); do
        rm -f "$A/$(basename "$d")"
        [ $look = off ] || sed "s|^Icon=$n\$|Icon=$f|" "$d" > "$A/$(basename "$d")"
    done
    [ -f "$A/$n.desktop" ] && grep -q "^X-Droidloom-Managed=true" "$A/$n.desktop" || continue
    if [ $look = cmf ]; then sed -i "s|^Icon=.*|Icon=$f|" "$A/$n.desktop"
    else sed -i "s|^Icon=.*|Icon=$n|" "$A/$n.desktop"; fi
done
# Bring-up tools stay installed but leave the app grid.
for n in cmake-gui qv4l2 qvidcap; do
    rm -f "$A/$n.desktop"
    [ $look = off ] || [ ! -f /usr/share/applications/$n.desktop ] || \
        sed '/^\[Desktop Entry\]/a NoDisplay=true' /usr/share/applications/$n.desktop > "$A/$n.desktop"
done
# Two apps each are called Settings and Files; name the Android ones.
for e in droidloom-5cf79f9d6ba0121521071b65313798c2:Settings droidloom-7cd01aaee55b37856f987425976ada58:Files; do
    f=$A/${e%%:*}.desktop; n=${e#*:}; [ -f $f ] || continue
    if [ $look = cmf ]; then sed -i "s|^Name=.*|Name=Android $(echo $n | tr A-Z a-z)|" $f
    else sed -i "s|^Name=.*|Name=$n|" $f; fi
done
chown -R tay:tay $A $H/.local/state/denial

# GTK and libadwaita apps.
if [ $look = cmf ]; then
    as_tay gsettings set org.gnome.desktop.interface color-scheme prefer-dark
    as_tay gsettings set org.gnome.desktop.interface accent-color orange
else
    as_tay gsettings reset org.gnome.desktop.interface color-scheme
    as_tay gsettings reset org.gnome.desktop.interface accent-color
fi

# kitty: an include after Denial's managed block, which Denial rewrites.
K=$H/.config/kitty/kitty.conf
sed -i '/^include tetris-rice.conf$/d' $K
if [ $look = cmf ]; then
    cp $R/kitty-tetris.conf $H/.config/kitty/tetris-rice.conf && chown tay:tay $H/.config/kitty/tetris-rice.conf
    echo "include tetris-rice.conf" >> $K
fi

# Live wallpaper (a user service; Denial pauses it under apps).
if [ $look = cmf ] && [ -x /usr/local/bin/tetris-dots ]; then
    install -m 644 $R/tetris-dots.service /etc/systemd/user/tetris-dots.service
    as_tay systemctl --user daemon-reload
    as_tay systemctl --user enable --now tetris-dots.service
elif [ -f /etc/systemd/user/tetris-dots.service ]; then
    as_tay systemctl --user disable --now tetris-dots.service
fi

# Android's Material You palette, when Android is up.
sp=$(pgrep -x system_server | head -1)
if [ -n "$sp" ]; then
    if [ $look = cmf ]; then
        v='{"android.theme.customization.system_palette":"FF6A1A","android.theme.customization.accent_color":"FF6A1A","android.theme.customization.color_source":"preset","android.theme.customization.theme_style":"TONAL_SPOT"}'
        nsenter -t $sp -a /system/bin/sh -c "PATH=/system/bin settings put secure theme_customization_overlay_packages '$v'" || true
    else
        nsenter -t $sp -a /system/bin/sh -c "PATH=/system/bin settings delete secure theme_customization_overlay_packages" >/dev/null || true
    fi
fi
echo "look: $look"
