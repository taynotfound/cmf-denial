#!/bin/bash
# Build Denial's NetworkManager (phonewave image/recipes/networkmanager-denial) on the phone with ModemManager
# support and install it. Denial's own build has -Dmodem_manager=false (its phones need no ModemManager), so since
# the update that brought it (Denial 0.7.4, 2026-12-17) NetworkManager had no wwan plugin and no mobile data here.
# Same recipe and patches, built natively instead of cross, pkgrel 1.1 so pacman keeps it over Denial's -1.
# When Denial raises its pkgrel, pacman will offer theirs again: run this once more (with PHONEWAVE_REV updated).
# usage: tools/build-nm.sh [root@10.77.71.2]
set -euo pipefail
TOP=$(cd "$(dirname "$0")/.." && pwd)
HOST=${1:-root@10.77.71.2}
PHONEWAVE_REV=8ad05d07263b6338f8b6d995c986e9bc5171655b
SRC=$TOP/out/phonewave
SSH=(ssh -i "$TOP/vault/keys/tetris_ed25519" -o BatchMode=yes "$HOST")
[ -d "$SRC/.git" ] || git clone -q https://github.com/denialwm/phonewave.git "$SRC"
git -C "$SRC" fetch -q origin
git -C "$SRC" checkout -q -f "$PHONEWAVE_REV"
R=$SRC/image/recipes/networkmanager-denial
grep -q -- '-Dmodem_manager=false' "$R/PKGBUILD" || { echo "recipe changed: no -Dmodem_manager=false" >&2; exit 1; }

tar -C "$R" -cf - . | "${SSH[@]}" 'B=/var/tmp/nm-build; rm -rf $B && mkdir -p $B && tar -xf - -C $B'
"${SSH[@]}" sh -s <<'PHONE'
set -e
B=/var/tmp/nm-build; cd $B
# Native build: no cross file, no sysroot helper; ModemManager on; libmm-glib as a dependency.
sed -i -e '/cross\.sh"$/d' -e 's/ --cross-file cross.ini//' -e 's/-Dmodem_manager=false/-Dmodem_manager=true/' \
    -e 's/^pkgrel=1$/pkgrel=1.1/' -e 's/^  wpa_supplicant$/  wpa_supplicant\n  libmm-glib/' \
    -e 's/aarch64-linux-gnu-strip/strip/' -e 's/\$((\$(nproc) - 4))/$(nproc)/' PKGBUILD
grep -q -- '-Dmodem_manager=true' PKGBUILD && grep -q '^pkgrel=1.1$' PKGBUILD && grep -q '^  libmm-glib$' PKGBUILD
pacman -S --noconfirm --needed base-devel meson ninja pkgconf glib2-devel python libmm-glib >/dev/null
chown -R tay:tay $B
# ModemManager.pc (needed by mm-glib.pc) is our own build's, under /usr/local.
runuser -u tay -- env PKG_CONFIG_PATH=/usr/local/lib/pkgconfig:/usr/local/share/pkgconfig sysroot=/ \
    makepkg -f --nodeps >/var/tmp/nm-build.log 2>&1 || { tail -30 /var/tmp/nm-build.log; exit 1; }
p=$(ls $B/networkmanager-denial-1.58.1-1.1-*.pkg.tar.*)
bsdtar -tf $p | grep -q 'libnm-device-plugin-wwan.so' || { echo "no wwan plugin in $p" >&2; exit 1; }
pacman -U --noconfirm $p >/dev/null
mkdir -p /var/cache/tetris && cp $p /var/cache/tetris/
pacman -Q networkmanager-denial
PHONE
echo "installed; restart NetworkManager or reboot to use it"
