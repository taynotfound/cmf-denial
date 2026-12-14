#!/bin/bash
# Draw the black and orange look (devices/tetris/rice) and put it on the phone:
# icons, still and live wallpaper, kitty colours, then rice.sh cmf.
# usage: tools/install-rice.sh [root@10.77.71.2]
set -euo pipefail
TOP=$(cd "$(dirname "$0")/.." && pwd)
HOST=${1:-root@10.77.71.2}
SRC=$TOP/devices/tetris/rice
OUT=$TOP/out/rice
SSH=(ssh -i "$TOP/vault/keys/tetris_ed25519" -o BatchMode=yes "$HOST")
SCP=(scp -q -i "$TOP/vault/keys/tetris_ed25519" -o BatchMode=yes)

rm -rf "$OUT" && mkdir -p "$OUT"
python3 -I "$SRC/make.py" "$OUT"
"${SSH[@]}" 'rm -rf /root/rice && mkdir -p /root/rice/icons /root/rice/tetris-dots'
"${SCP[@]}" "$OUT"/cmf/icons/*.png "$HOST:/root/rice/icons/"
"${SCP[@]}" "$OUT/cmf/tetris-dots.png" "$SRC/rice.sh" "$SRC/kitty-tetris.conf" "$SRC/icons.py" "$SRC/open-link.py" \
    "$SRC/tetris-icons.service" "$SRC/tetris-icons.path" "$HOST:/root/rice/"
"${SCP[@]}" "$SRC"/tetris-dots/* "$HOST:/root/rice/tetris-dots/"
"${SSH[@]}" sh -s <<'PHONE'
set -e
H=/home/tay; R=$H/.local/share/tetris-rice
rm -rf $R/cmf && mkdir -p $R/cmf $H/Pictures/Wallpapers
cp /root/rice/icons/*.png $R/cmf/
cp /root/rice/kitty-tetris.conf /root/rice/icons.py /root/rice/open-link.py /root/rice/tetris-icons.service /root/rice/tetris-icons.path \
    /root/rice/tetris-dots/tetris-dots.service $R/
cp /root/rice/tetris-dots.png $H/Pictures/Wallpapers/
chown -R tay:tay $R $H/Pictures/Wallpapers
sh /root/rice/tetris-dots/build.sh
install -m 755 /root/rice/rice.sh /root/rice.sh
sh /root/rice.sh cmf
PHONE
