#!/bin/bash
# Build PanVK (Mesa's Vulkan driver for Mali) as an Android HAL for Droidloom, into
# out/android-panvk/vulkan.panfrost.so; tools/install-android-vulkan.sh puts it on the phone.
# Same Mesa commit as the host's mesa-denial (refs/phonewave/image/recipes/mesa-denial), plus
# devices/tetris/mesa-android/*.patch. Two stages, as in that recipe: Mesa's OpenCL C compilers for
# this PC (panfrost's precompiled kernels need them), then the driver with the NDK.
# Needs: clang and LLVM (this PC's), python3, ninja, the Android SDK with sdkmanager. Downloads, into
# out/: NDK 30 (sdkmanager), the Mesa tarball, meson and mako (pip), libdrm (meson wrap), and Arch's
# libclc and spirv-llvm-translator for this LLVM (checked against pacman's sync database), unpacked
# here, not installed.
# usage: tools/build-android-panvk.sh
set -euo pipefail
TOP=$(cd "$(dirname "$0")/.." && pwd)
W=$TOP/out/android-panvk
SDK=${ANDROID_HOME:-$HOME/Android/Sdk}
NDKV=30.0.16248370
NDK=$SDK/ndk/$NDKV/toolchains/llvm/prebuilt/linux-x86_64
COMMIT=98a55f454dff645be1c88284634126a2c17fd416
SHA=8680872b4069a664f222b95063b16aa58923933a50aef7273a074913a52d1c26
SRC=$W/mesa-$COMMIT
mkdir -p "$W/dl" "$W/deps" "$W/pc" "$W/emptypc"

[ -x "$NDK/bin/aarch64-linux-android35-clang" ] ||
    "$SDK/cmdline-tools/latest/bin/sdkmanager" --install "ndk;$NDKV" </dev/null
[ -d "$W/venv" ] || { python3 -m venv "$W/venv"; "$W/venv/bin/pip" install -q meson mako pyyaml packaging; }
export PATH=$W/clc-root/bin:$W/venv/bin:$PATH

if [ ! -d "$SRC" ]; then
    [ -f "$W/dl/mesa.tar.gz" ] || curl -sSfL -o "$W/dl/mesa.tar.gz" \
        "https://gitlab.freedesktop.org/mesa/mesa/-/archive/$COMMIT/mesa-$COMMIT.tar.gz"
    echo "$SHA  $W/dl/mesa.tar.gz" | sha256sum -c --quiet
    tar -xzf "$W/dl/mesa.tar.gz" -C "$W"
    for p in "$TOP"/devices/tetris/mesa-android/*.patch; do patch -d "$SRC" -Np1 -s < "$p"; done
fi

# libclc and the SPIR-V translator, at this PC's LLVM version, from the package mirror.
if ! PKG_CONFIG_PATH=$W/pc pkg-config --exists libclc LLVMSPIRVLib; then
    for u in $(pacman -Sp libclc spirv-llvm-translator); do
        f=$W/dl/$(basename "$u")
        [ -f "$f" ] || curl -sSfL -o "$f" "$u"
        sum=$(for db in /var/lib/pacman/sync/*.db; do bsdtar -xOf "$db" '*/desc' 2>/dev/null; done |
            awk -v n="$(basename "$u")" '/^%FILENAME%/{getline; x=$0} /^%SHA256SUM%/{getline; if (x==n) print $0}' | head -1)
        echo "$sum  $f" | sha256sum -c --quiet
        bsdtar -xf "$f" -C "$W/deps"
    done
    for f in "$W"/deps/usr/lib/pkgconfig/LLVMSPIRVLib.pc "$W"/deps/usr/share/pkgconfig/libclc.pc; do
        sed "s|=/usr|=$W/deps/usr|; s|^prefix=.*|prefix=$W/deps/usr|" "$f" > "$W/pc/$(basename "$f")"
    done
fi

unset CFLAGS CXXFLAGS LDFLAGS
if [ ! -x "$W/clc-root/bin/panfrost_compile" ]; then
    (
        export PKG_CONFIG_PATH=$W/pc LD_LIBRARY_PATH=$W/deps/usr/lib
        meson setup "$SRC" "$W/clc" --buildtype release \
            -D gallium-drivers=panfrost -D panfrost-rust=false -D vulkan-drivers= \
            -D platforms= -D glx=disabled -D egl=disabled -D gbm=disabled \
            -D gles1=disabled -D gles2=disabled -D llvm=enabled \
            -D valgrind=disabled -D libunwind=disabled \
            -D mesa-clc=enabled -D precomp-compiler=enabled
        meson compile -C "$W/clc" mesa_clc vtn_bindgen2 panfrost_compile
        install -Dm755 -t "$W/clc-root/bin" "$W/clc/src/compiler/clc/mesa_clc" \
            "$W/clc/src/compiler/spirv/vtn_bindgen2" "$W/clc/src/panfrost/clc/panfrost_compile"
    )
fi
export LD_LIBRARY_PATH=$W/deps/usr/lib

cat > "$W/android.ini" <<EOF
[binaries]
c = '$NDK/bin/aarch64-linux-android35-clang'
cpp = '$NDK/bin/aarch64-linux-android35-clang++'
ar = '$NDK/bin/llvm-ar'
strip = '$NDK/bin/llvm-strip'
pkg-config = 'pkg-config'

[built-in options]
c_link_args = ['-static-libstdc++']
cpp_link_args = ['-static-libstdc++']

[properties]
pkg_config_libdir = ['$W/emptypc']

[host_machine]
system = 'android'
cpu_family = 'aarch64'
cpu = 'armv8'
endian = 'little'
EOF
# libdrm is linked in (meson wrap), so the HAL needs only Android's LLNDK libraries.
[ -d "$W/android" ] || meson setup "$SRC" "$W/android" --cross-file "$W/android.ini" \
    --buildtype release -D b_ndebug=true -D allow-fallback-for=libdrm \
    -D platforms=android -D android-stub=true -D platform-sdk-version=35 -D android-libbacktrace=disabled \
    -D vulkan-drivers=panfrost -D gallium-drivers= -D glx=disabled -D egl=disabled -D gbm=disabled \
    -D gles1=disabled -D gles2=disabled -D opengl=false -D llvm=disabled \
    -D mesa-clc=system -D precomp-compiler=system -D panfrost-rust=false \
    -D xmlconfig=disabled -D zstd=disabled -D expat=disabled -D valgrind=disabled -D libunwind=disabled \
    -D vulkan-layers= -D tools= -D video-codecs= -D libdrm:default_library=static
meson compile -C "$W/android"
"$NDK/bin/llvm-strip" -o "$W/vulkan.panfrost.so" "$W/android/src/panfrost/vulkan/libvulkan_panfrost.so"
# The HAL must link only libraries Android's vendor namespace offers.
want="libc.so libdl.so libhardware.so liblog.so libm.so libnativewindow.so libsync.so libz.so"
got=$("$NDK/bin/llvm-readelf" -d "$W/vulkan.panfrost.so" | sed -n 's/.*NEEDED.*\[\(.*\)\]/\1/p' | sort | xargs)
[ "$got" = "$want" ] || { echo "unexpected NEEDED: $got" >&2; exit 1; }
echo "$W/vulkan.panfrost.so"
