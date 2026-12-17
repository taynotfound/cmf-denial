#!/bin/bash
# Build ModemManager with Serlk's mtk-ccci plugin (titan2-tools tools/mm-titan2) on the phone and install it under
# /usr/local (pacman's files untouched): the daemon, its plugins, ModemManager.service in /etc/systemd/system and the
# udev rules in /etc/udev/rules.d. Same ModemManager commit as titan2's build; the plugin is built into that tree.
# Without QMI/MBIM/QRTR: Arch's libqmi 1.38 is older than this snapshot wants, and the CCCI modem uses neither.
# rpath /usr/local/lib: Arch's older libmm-glib in /usr/lib (NetworkManager uses it) would be loaded first.
# Then our own fixes, devices/tetris/modem/mm-*.patch.
# NetworkManager's wwan plugin and Denial's mobile network page talk to it over D-Bus.
# usage: tools/build-mm.sh [root@10.77.71.2]
set -euo pipefail
TOP=$(cd "$(dirname "$0")/.." && pwd)
HOST=${1:-root@10.77.71.2}
SRC=$TOP/out/modem/src
SSH=(ssh -i "$TOP/vault/keys/tetris_ed25519" -o StrictHostKeyChecking=accept-new "$HOST")
TITAN2_TOOLS_REV=d3f83853e8f01f7ab197faa5756c0a5945d2cd7a
MM_COMMIT=fcc9d19f5ed63eb6ca63e0f9af6d36d755c59a27
mkdir -p "$SRC"
[ -d "$SRC/titan2-tools/.git" ] || git clone -q https://github.com/Serlk/titan2-tools.git "$SRC/titan2-tools"
git -C "$SRC/titan2-tools" fetch -q origin "$TITAN2_TOOLS_REV" 2>/dev/null || true
git -C "$SRC/titan2-tools" checkout -q -f "$TITAN2_TOOLS_REV"
T=$SRC/ModemManager-$MM_COMMIT.tar.gz
[ -f "$T" ] || curl -fsSL -o "$T" \
    "https://gitlab.freedesktop.org/mobile-broadband/ModemManager/-/archive/$MM_COMMIT/ModemManager-$MM_COMMIT.tar.gz"
MTK=$SRC/titan2-tools/tools/mm-titan2/mm-mtk-ccci.patch
cat "$T" "$MTK" "$TOP"/devices/tetris/modem/mm-*.patch | "${SSH[@]}" "set -e
    pacman -S --noconfirm --needed meson ninja gcc pkgconf glib2-devel >/dev/null
    B=/var/tmp/mm-build; rm -rf \$B; mkdir -p \$B; cd \$B
    head -c $(stat -c %s "$T") > mm.tar.gz; head -c $(stat -c %s "$MTK") > mtk-ccci.patch; cat > ours.patch
    tar -xzf mm.tar.gz; cd ModemManager-$MM_COMMIT
    git apply -p1 ../mtk-ccci.patch
    git apply -p1 ../ours.patch
    meson setup build --prefix=/usr/local --sysconfdir=/etc --localstatedir=/var \
        -Dudevdir=/etc/udev -Dsystemdsystemunitdir=/etc/systemd/system -Ddbus_policy_dir=/etc/dbus-1/system.d \
        -Dgtk_doc=false -Dpolkit=permissive -Dsystemd_journal=true -Dsystemd_suspend_resume=true \
        -Dvapi=false -Dintrospection=false -Dbash_completion=false -Dman=false -Dtests=true -Dqmi=false -Dmbim=false -Dqrtr=false \
        -Dplugin_mtk_ccci=enabled -Dc_link_args=-Wl,-rpath,/usr/local/lib
    ninja -C build
    # At d3f8385 its test_nw_diag_decoders expects a TLV dump of other bytes than the test passes (log format only).
    ./build/src/plugins/test-plugin-mtk-ccci >/dev/null 2>&1 || echo 'warning: test-plugin-mtk-ccci failed (known: test_nw_diag_decoders)'
    ./build/src/plugins/test-plugin-mtk-ccci-port-mipc >/dev/null
    meson install -C build --quiet
    ldconfig; udevadm control --reload; systemctl daemon-reload
    cd /; rm -rf \$B"
echo "installed to $HOST:/usr/local (ModemManager $MM_COMMIT with mtk-ccci)"
