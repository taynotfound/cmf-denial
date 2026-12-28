#!/bin/bash
# Build Denial's Settings and Phone (Calls and Messages in one) and Phonewave's
# calls-manager and braun with this phone's patches (devices/tetris/apps/,
# devices/tetris/camera/braun/), cross-compiled here for the phone, and
# install them on it: Settings and the services in /usr/local/bin, Phone in
# /usr/local/lib/denial-apps (`calls` and `messages` link to it; the notifier
# starts the `phone` beside it). Desktop entries and drop-ins in devices/tetris/rootfs
# (also put there by this script) make the launcher and the services run those
# copies; calls-manager finds Calls through its desktop entry.
#
# Not on the phone: a full build there resets it (see PORTING-cmf.md).
#
# usage: tools/build-apps.sh [--no-install] [root@10.77.71.2]
# Needs: refs/denial-apps and refs/phonewave (tools/fetch-references.sh), the
# aarch64 toolchain and phone sysroot in out/rust (see PORTING-cmf.md, braun).
set -euo pipefail
TOP=$(cd "$(dirname "$0")/.." && pwd)
INSTALL=1
[ "${1:-}" = --no-install ] && { INSTALL=0; shift; }
HOST=${1:-root@10.77.71.2}
OUT=$TOP/out
APPS=$OUT/apps
SYSROOT=$OUT/rust/phone

# denial-apps and gpui as in Denial 0.7.12's settings/SOURCE_LOCK.json; phonewave main on 2026-12-28 (calls-manager
# rings with the tone picked in Settings, through denial-sounds; braun as the Camera there expects).
DENIAL_APPS_REV=1a91d9e3749c487d2a04b1e8fa43e889bb9f244f
GPUI_REV=559328586ce062d375fa6e79be13d8a8468b5ac4
PHONEWAVE_REV=eef82d6baebd0c01214ad00b3b9549d96155c269

mkdir -p "$APPS"
fresh() {  # fresh DIR URL REV: a clean checkout of REV
    [ -d "$1/.git" ] || git clone -q --filter=blob:none "$2" "$1"
    git -C "$1" fetch -q origin "$3" 2>/dev/null || true
    git -C "$1" checkout -q -f "$3"
    git -C "$1" clean -qfdx
}
fresh "$APPS/denial-apps" https://github.com/denialwm/denial-apps.git $DENIAL_APPS_REV
fresh "$APPS/gpui" https://github.com/denialwm/gpui.git $GPUI_REV
fresh "$APPS/phonewave" https://github.com/denialwm/phonewave.git $PHONEWAVE_REV
git -C "$APPS/denial-apps" apply "$TOP/devices/tetris/apps/settings-tetris.patch"
# The CMF style for Phone (Settings > Style (CMF) > Phone apps).
git -C "$APPS/denial-apps" apply "$TOP/devices/tetris/apps/cmf-style.patch"
for p in "$TOP"/devices/tetris/camera/braun/*.patch; do
    git -C "$APPS/phonewave" apply --directory=services/camera/braun "$p"
done

export PKG_CONFIG_ALLOW_CROSS=1 PKG_CONFIG_SYSROOT_DIR=$SYSROOT
export PKG_CONFIG_LIBDIR=$SYSROOT/usr/lib/pkgconfig:$SYSROOT/usr/share/pkgconfig
export RUSTC=$OUT/rust/tc/bin/rustc
export CC_aarch64_unknown_linux_gnu=$OUT/rust/aarch64-cc CXX_aarch64_unknown_linux_gnu=$OUT/rust/aarch64-cc
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=$OUT/rust/aarch64-cc
export CARGO_TARGET_DIR=$OUT/apps-target
REL=$CARGO_TARGET_DIR/aarch64-unknown-linux-gnu/release
(cd "$APPS/denial-apps/apps/settings" && cargo build --release --locked --target aarch64-unknown-linux-gnu -p settings)
# A Cargo.toml left in out/apps (tools/install-contacts.sh keeps Settings' there while it builds) would be taken for
# the workspace above Phonewave's braun, which Camera, a member of this workspace, uses.
rm -f "$APPS/Cargo.toml" "$APPS/Cargo.lock"
(cd "$APPS/denial-apps" && cargo build --release --locked --target aarch64-unknown-linux-gnu -p phone)
(cd "$APPS/phonewave/services/modem/calls-manager" && cargo build --release --locked --target aarch64-unknown-linux-gnu)
(cd "$APPS/phonewave/services/camera/braun" && cargo build --release --locked --target aarch64-unknown-linux-gnu)

[ $INSTALL = 1 ] || exit 0
SSH=(ssh -i "$TOP/vault/keys/tetris_ed25519" -o StrictHostKeyChecking=accept-new "$HOST")
ROOTFS=$TOP/devices/tetris/rootfs
tar -cf - -C "$REL" settings calls-manager braun braunctl phone messages-notifier \
    -C "$ROOTFS" usr/local/share/applications/org.denialwm.Calls.desktop \
    usr/local/share/applications/org.denialwm.Messages.desktop \
    etc/systemd/user/messages-notifier.service.d/tetris.conf | "${SSH[@]}" 'set -e
    mkdir -p /tmp/apps && tar -xf - -C /tmp/apps
    install -m755 /tmp/apps/settings /usr/local/bin/denial-settings
    install -m755 /tmp/apps/calls-manager /usr/local/bin/calls-manager
    install -m755 /tmp/apps/braun /tmp/apps/braunctl /usr/local/bin/
    install -Dm755 -t /usr/local/lib/denial-apps /tmp/apps/phone /tmp/apps/messages-notifier
    # Phone is Calls and Messages in one; called `messages` it opens on Messages.
    for name in calls messages; do ln -sf phone /usr/local/lib/denial-apps/$name; done
    for f in usr/local/share/applications/org.denialwm.Calls.desktop \
        usr/local/share/applications/org.denialwm.Messages.desktop \
        etc/systemd/user/messages-notifier.service.d/tetris.conf; do
        install -Dm644 /tmp/apps/$f /$f
    done
    rm -rf /tmp/apps
    systemctl --user -M tay@ daemon-reload
    systemctl --user -M tay@ try-restart messages-notifier.service
    echo installed'
