#!/bin/bash
# Builds Denial for the CMF Phone 1: upstream's own package, with deniald and the
# plugin kit's patched sources rebuilt from patches/ on top of the same release tag.
#
#   build.sh OUT        (inside Arch Linux ARM, aarch64, as a user that may sudo pacman)
#
# The upstream version comes from the phones' repository (packages.denialwm.org), so
# the result always matches what a phone would install from Denial. The package keeps
# upstream's name and version with pkgrel UPSTREAM_REL.CMF_BUILD (CMF_BUILD, default 1),
# so it wins over upstream's from a repository listed before [denial].
set -euo pipefail
OUT=$(realpath -m "$1"); HERE=$(dirname "$(realpath "$0")")
REPO=https://packages.denialwm.org/arch/aarch64
WORK=$(mktemp -d); trap 'rm -rf "$WORK"' EXIT
mkdir -p "$OUT"

# 1. The upstream package phones get now, checked against Denial's release key.
curl -fsSL "$REPO/denial.db" -o "$WORK/denial.db"
mkdir "$WORK/db" && bsdtar -xf "$WORK/denial.db" -C "$WORK/db"
entry=$(ls -d "$WORK"/db/denial-[0-9]* | head -1)
file=$(awk '/^%FILENAME%/{getline; print}' "$entry/desc")
version=$(awk '/^%VERSION%/{getline; print}' "$entry/desc")   # e.g. 0.7.3-1
curl -fsSL "$REPO/$file" -o "$WORK/$file"
curl -fsSL "$REPO/$file.sig" -o "$WORK/$file.sig"
export GNUPGHOME="$WORK/gnupg"; mkdir -m700 "$GNUPGHOME"
gpg -q --import "$HERE/denial-repo-key.asc"
gpg -q --verify "$WORK/$file.sig" "$WORK/$file"
echo "upstream denial $version"

# 2. The same release's source with our patches; deniald built from it.
tag=v${version%-*}
git clone -q --depth 1 --branch "$tag" https://github.com/denialwm/denial.git "$WORK/src"
git -C "$WORK/src" -c user.name=cmf-denial -c user.email=cmf-denial@users.noreply.github.com \
    am -q "$HERE"/patches/*.patch
(cd "$WORK/src/compositor" && { ! command -v rustup >/dev/null || rustup toolchain install >/dev/null; } && cargo build --release --locked --features flutter --bin deniald)
deniald=$WORK/src/target/release/deniald
[ -x "$deniald" ] || deniald=$WORK/src/compositor/target/release/deniald

# 3. Upstream's files, our deniald, and the patched kit sources with their checksums.
root=$WORK/root; mkdir "$root"
bsdtar -xf "$WORK/$file" -C "$root"
install -m755 "$deniald" "$root/usr/bin/deniald"
kit=$root/usr/lib/denial/plugin-build-kit
changed=$(git -C "$WORK/src" diff --name-only "$tag" HEAD -- packages plugins)
python3 - "$kit" "$WORK/src" $changed <<'PY'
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

# 4. Packaged again under upstream's name, metadata from upstream's .PKGINFO.
info=$root/.PKGINFO
list() { grep "^$1 = " "$info" | sed "s/^$1 = //" | sed "s/.*/'&'/" | tr '\n' ' '; }
mkdir "$WORK/pkg"
cat > "$WORK/pkg/PKGBUILD" <<PKG
pkgname=denial
pkgver=${version%-*}
pkgrel=${version##*-}.${CMF_BUILD:-1}
pkgdesc="$(grep '^pkgdesc = ' "$info" | sed 's/^pkgdesc = //;s/"/\\"/g') (CMF Phone 1 patches)"
arch=(aarch64)
url=https://github.com/taynotfound/cmf-denial
license=($(list license))
depends=($(list depend))
optdepends=($(list optdepend))
provides=($(list provides))
conflicts=($(list conflict))
replaces=($(list replaces))
backup=($(list backup))
options=(!strip !debug !lto)
package() { cp -a "$root"/usr \$( [ -d "$root"/etc ] && echo "$root"/etc ) "\$pkgdir"/; }
PKG
extra=$(ls -A "$root" | grep -vxE '\.(PKGINFO|MTREE|BUILDINFO)|usr|etc' || true)
[ -z "$extra" ] || { echo "upstream ships more top-level paths: $extra" >&2; exit 1; }
[ ! -e "$root/.INSTALL" ] || { echo "upstream now has an install script; carry it over" >&2; exit 1; }
chmod -R a+rX "$WORK"
(cd "$WORK/pkg" && PKGDEST="$OUT" makepkg -f --nodeps)
echo "built: $(ls "$OUT"/denial-*.pkg.tar.*)"
