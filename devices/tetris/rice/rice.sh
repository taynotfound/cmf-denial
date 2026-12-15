#!/bin/sh
# rice.sh cmf|off: black and orange look for Denial (live and still wallpaper, accent,
# lock clock, our Maerz fonts, app icons, GTK, kitty, Android palette). "off" puts back what was there.
# Run as root on the phone, after tetris-dots/build.sh.
set -e
look=$1; H=/home/tay; R=$H/.local/share/tetris-rice; S=$H/.config/denial/settings.json
A=$H/.local/share/applications
case $look in cmf|off) ;; *) echo "usage: rice.sh cmf|off"; exit 1;; esac
[ -f /root/settings.json.pre-rice ] || cp -p $S /root/settings.json.pre-rice
as_tay() { runuser -u tay -- env HOME=$H XDG_RUNTIME_DIR=/run/user/1000 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus "$@"; }

# Fonts first: Denial and GTK look the family up through fontconfig.
F=$H/.local/share/fonts/maerz
rm -rf $F
if [ $look = cmf ]; then
    mkdir -p $F && cp $R/fonts/*.ttf $F/ && chown -R tay:tay $H/.local/share/fonts
fi
as_tay fc-cache $H/.local/share/fonts >/dev/null 2>&1 || true

# Denial: accent, dark scheme, font, lock clock. deniald reloads the file on its own.
as_tay python3 - "$S" "$look" <<'PY'
import json, os, sys
p, look = sys.argv[1], sys.argv[2]
d = json.load(open(p)); a = d.setdefault("appearance", {}); l = d.setdefault("lockScreen", {})
if look == "cmf":
    a.update(accentSource="custom", customAccentColor=0xFFFF6A1A, colorSchemePreference="preferDark",
             pauseLiveWallpaperUnderApps=True, fontFamily="Maerz")
    l.update(clockStyle="mono", dimAmount=0.1)
else:
    a.update(accentSource="custom", customAccentColor=4291869951, colorSchemePreference="preferDark")
    a.pop("pauseLiveWallpaperUnderApps", None)
    a.pop("fontFamily", None)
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

# Icons, now and after every install (tetris-icons.path runs icons.py again).
install -m 644 $R/tetris-icons.service $R/tetris-icons.path /etc/systemd/user/
as_tay env TETRIS_ICONS_SETTLE=0 python3 -I $R/icons.py $look
as_tay systemctl --user daemon-reload
if [ $look = cmf ]; then as_tay systemctl --user enable --now tetris-icons.path
else as_tay systemctl --user disable --now tetris-icons.path; fi

# Web links open in Firefox for Android: desktop Firefox is too heavy for this CPU (icons.py
# hides it). A hidden entry of our own, since Droidloom rewrites its entries on every install.
L=$A/tetris-links.desktop
sed -i '/^x-scheme-handler\/https\?=tetris-links.desktop;\?$/d' $H/.config/mimeapps.list 2>/dev/null || true
rm -f $L
if [ $look = cmf ]; then
    printf '%s\n' '[Desktop Entry]' 'Type=Application' 'Name=Firefox for Android' \
        "Exec=/usr/bin/python3 -I $R/open-link.py %u" \
        'MimeType=x-scheme-handler/http;x-scheme-handler/https;' 'NoDisplay=true' 'X-Tetris-Rice=true' > $L
    chown tay:tay $L
    for s in http https; do as_tay gio mime x-scheme-handler/$s tetris-links.desktop >/dev/null; done
fi
chown -R tay:tay $A $H/.local/state/denial

# GTK and libadwaita apps.
if [ $look = cmf ]; then
    as_tay gsettings set org.gnome.desktop.interface color-scheme prefer-dark
    as_tay gsettings set org.gnome.desktop.interface accent-color orange
    as_tay gsettings set org.gnome.desktop.interface font-name 'Maerz 11'
    as_tay gsettings set org.gnome.desktop.interface document-font-name 'Maerz 11'
    as_tay gsettings set org.gnome.desktop.interface monospace-font-name 'Maerz Mono 11'
else
    for k in color-scheme accent-color font-name document-font-name monospace-font-name; do
        as_tay gsettings reset org.gnome.desktop.interface $k
    done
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
    install -m 644 $R/tetris-dots.service $R/tetris-dots.path /etc/systemd/user/
    as_tay systemctl --user daemon-reload
    as_tay systemctl --user enable --now tetris-dots.service tetris-dots.path
elif [ -f /etc/systemd/user/tetris-dots.service ]; then
    as_tay systemctl --user disable --now tetris-dots.service tetris-dots.path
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
