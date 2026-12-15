#!/bin/bash
# Builds Denial for the CMF Phone 1: upstream's own packages, with deniald and the plugin
# kit's patched sources rebuilt from patches/ on top of the same release tag.
#
#   build.sh OUT        (inside Arch Linux ARM, aarch64, as a normal user)
#
# The upstream version comes from the phones' repository (packages.denialwm.org), so the
# result always matches what a phone would install from Denial. Each package keeps
# upstream's name and version with pkgrel UPSTREAM_REL.CMF_BUILD (CMF_BUILD, default 1),
# and provides upstream's exact version, which other packages depend on
# (denial-plugin-manager needs denial=VERSION).
set -euo pipefail
OUT=$(realpath -m "$1"); HERE=$(dirname "$(realpath "$0")")
REPO=https://packages.denialwm.org/arch/aarch64
WORK=$(mktemp -d); trap 'rm -rf "$WORK"' EXIT
mkdir -p "$OUT"
export GNUPGHOME="$WORK/gnupg"; mkdir -m700 "$GNUPGHOME"
gpg -q --import "$HERE/denial-repo-key.asc"
# The phones' own repository: wallpaper-depth (phonewave's) comes from there.
PHONE=https://packages.denialwm.org/phone/aarch64
for r in "$REPO/denial.db" "$PHONE/denial-phone.db"; do
    curl -fsSL "$r" -o "$WORK/repo.db"
    mkdir -p "$WORK/db" && bsdtar -xf "$WORK/repo.db" -C "$WORK/db"
    for d in "$WORK"/db/*/; do [ -e "$d/server" ] || echo "${r%/*}" > "$d/server"; done
done

# fetch NAME: upstream's package, signature checked, extracted to $WORK/NAME; prints its version.
fetch() {
    local entry file server
    entry=$(dirname "$(awk -v n="$1" '/^%NAME%/{getline; if ($0 == n) print FILENAME}' "$WORK"/db/*/desc)")
    file=$(awk '/^%FILENAME%/{getline; print}' "$entry/desc")
    server=$(cat "$entry/server")
    curl -fsSL "$server/$file" -o "$WORK/$file"
    curl -fsSL "$server/$file.sig" -o "$WORK/$file.sig"
    gpg -q --verify "$WORK/$file.sig" "$WORK/$file" 2>/dev/null
    mkdir "$WORK/$1" && bsdtar -xf "$WORK/$file" -C "$WORK/$1"
    awk '/^%VERSION%/{getline; print}' "$entry/desc"
}
version=$(fetch denial)                      # e.g. 0.7.3-1
[ "$(fetch denial-plugin-manager)" = "$version" ] || { echo "denial and its plugin manager differ upstream" >&2; exit 1; }
echo "upstream denial $version"

# The same release's source with our patches; deniald built from it.
tag=v${version%-*}
git clone -q --depth 1 --branch "$tag" https://github.com/denialwm/denial.git "$WORK/src"
git -C "$WORK/src" -c user.name=cmf-denial -c user.email=cmf-denial@users.noreply.github.com \
    am -q "$HERE"/patches/*.patch
(cd "$WORK/src/compositor" && { ! command -v rustup >/dev/null || rustup toolchain install >/dev/null; } \
    && cargo build --release --locked --features flutter --bin deniald)
deniald=$(ls "$WORK"/src/target/release/deniald "$WORK"/src/compositor/target/release/deniald 2>/dev/null || true)
install -m755 "$deniald" "$WORK/denial/usr/bin/deniald"

# The patched kit sources, with their kit.json checksums.
kit=$WORK/denial-plugin-manager/usr/lib/denial/plugin-build-kit
python3 - "$kit" "$WORK/src" $(git -C "$WORK/src" diff --name-only "$tag" HEAD -- packages plugins) <<'PY'
import hashlib, json, shutil, sys
kit, src, paths = sys.argv[1], sys.argv[2], sys.argv[3:]
meta = json.load(open(f"{kit}/kit.json"))
for path in paths:
    key = f"runtime/{path}"
    if key not in meta["files"]:
        continue  # not shipped in the kit
    shutil.copyfile(f"{src}/{path}", f"{kit}/{key}")
    meta["files"][key] = hashlib.sha256(open(f"{kit}/{key}", "rb").read()).hexdigest()
    print("kit:", key)
json.dump(meta, open(f"{kit}/kit.json", "w"), indent=2, sort_keys=True)
PY

# repack NAME [VERSION]: packaged again under upstream's name, metadata from upstream's .PKGINFO;
# VERSION is upstream's (default: Denial's).
repack() {
    local root=$WORK/$1 info=$WORK/$1/.PKGINFO extra version=${2:-$version}
    list() { grep "^$1 = " "$info" | sed "s/^$1 = //" | sed "s/.*/'&'/" | tr '\n' ' '; }
    extra=$(ls -A "$root" | grep -vxE '\.(PKGINFO|MTREE|BUILDINFO)|usr|etc' || true)
    [ -z "$extra" ] || { echo "$1: upstream ships more top-level paths: $extra" >&2; exit 1; }
    [ ! -e "$root/.INSTALL" ] || { echo "$1: upstream has an install script; carry it over" >&2; exit 1; }
    mkdir "$WORK/pkg-$1"
    cat > "$WORK/pkg-$1/PKGBUILD" <<PKG
pkgname=$1
pkgver=${version%-*}
pkgrel=${version##*-}.${CMF_BUILD:-1}
pkgdesc="$(grep '^pkgdesc = ' "$info" | sed 's/^pkgdesc = //;s/"/\\"/g') (CMF Phone 1 patches)"
arch=(aarch64)
url=https://github.com/taynotfound/cmf-denial
license=($(list license))
depends=($(list depend))
optdepends=($(list optdepend))
provides=('$1=$version' $(list provides))
conflicts=($(list conflict))
replaces=($(list replaces))
backup=($(list backup))
options=(!strip !debug !lto)
package() { cp -a "$root"/usr \$( [ -d "$root"/etc ] && echo "$root"/etc ) "\$pkgdir"/; }
PKG
    (cd "$WORK/pkg-$1" && PKGDEST="$OUT" makepkg -f --nodeps)
}
repack denial
repack denial-plugin-manager

# wallpaper-depth: phonewave's, rebuilt with phonewave/*.patch (PanVK's adapter), same models.
# It runs on the CPU (Mesa's lavapipe, kept private to it): on PanVK its models held the GPU and froze
# the screen for minutes. CMF_DEPTH=0 leaves it out.
if [ "${CMF_DEPTH:-1}" = 1 ]; then
depth=$(fetch wallpaper-depth)
git clone -q --depth 1 https://github.com/denialwm/phonewave.git "$WORK/phonewave"
git -C "$WORK/phonewave" -c user.name=cmf-denial -c user.email=cmf-denial@users.noreply.github.com \
    am -q "$HERE"/phonewave/*.patch
echo "phonewave $(git -C "$WORK/phonewave" rev-parse --short HEAD~1), upstream wallpaper-depth $depth"
# No toolchain file there: rustup (as on CI) needs a default.
{ ! command -v rustup >/dev/null || rustup default stable >/dev/null; }
(cd "$WORK/phonewave/services/wallpaper/wallpaper-depth" && cargo build --release --locked)
lib=$WORK/wallpaper-depth/usr/lib/wallpaper-depth
install -Dm755 "$WORK/phonewave/services/wallpaper/wallpaper-depth/target/release/wallpaper-depth" "$lib/wallpaper-depth"
# lavapipe from Arch Linux ARM's vulkan-swrast (signature checked by pacman), its ICD pointing at our copy.
mkdir "$WORK/swrast-pkg" "$WORK/swrast"
sudo pacman -Sddw --noconfirm --cachedir "$WORK/swrast-pkg" vulkan-swrast >/dev/null
bsdtar -xf "$(ls "$WORK"/swrast-pkg/vulkan-swrast-*.pkg.tar.* | grep -v '\.sig$')" -C "$WORK/swrast"
install -m755 "$WORK/swrast/usr/lib/libvulkan_lvp.so" "$lib/libvulkan_lvp.so"
sed "s#\"library_path\": *\"[^\"]*\"#\"library_path\": \"/usr/lib/wallpaper-depth/libvulkan_lvp.so\"#" \
    "$WORK/swrast/usr/share/vulkan/icd.d/lvp_icd.json" > "$lib/lvp_icd.json"
grep -q /usr/lib/wallpaper-depth/libvulkan_lvp.so "$lib/lvp_icd.json"
cp -r "$WORK/swrast/usr/share/licenses/vulkan-swrast" "$WORK/wallpaper-depth/usr/share/licenses/" 2>/dev/null || true
grep '^depend = ' "$WORK/swrast/.PKGINFO" | grep -vxF -f <(grep '^depend = ' "$WORK/wallpaper-depth/.PKGINFO") \
    >> "$WORK/wallpaper-depth/.PKGINFO" || true
install -m755 "$HERE/wallpaper-depth.sh" "$WORK/wallpaper-depth/usr/bin/wallpaper-depth"
repack wallpaper-depth "$depth"
fi
ls "$OUT"
