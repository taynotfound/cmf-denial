#!/bin/sh
# For every file that cmf-mainline's kernel patches create or change, say whether a
# linux-perpetua checkout already has it. Files perpetua lacks are what track B must add.
# Usage: tools/patch-coverage.sh [PERPETUA_DIR] [CMF_MAINLINE_DIR]
set -eu
cd "$(dirname "$0")/.."
perp=${1:-refs/linux-perpetua}
cmf=${2:-refs/cmf-mainline}
[ -d "$perp/.git" ] && [ -d "$cmf/kernel/patches" ] || {
    echo "need $perp and $cmf (run tools/fetch-references.sh linux-perpetua cmf-mainline)" >&2; exit 1; }

files=$(mktemp); trap 'rm -f "$files"' EXIT
git -C "$perp" ls-tree -r --name-only HEAD > "$files"

have=0; missing=0
for p in "$cmf"/kernel/patches/*.patch; do
    echo "== $(basename "$p")"
    for f in $(sed -n 's#^+++ b/##p' "$p" | sort -u); do
        if grep -qxF "$f" "$files"; then
            echo "   have     $f"; have=$((have + 1))
        else
            echo "   MISSING  $f"; missing=$((missing + 1))
        fi
    done
done
echo
echo "perpetua $(git -C "$perp" rev-parse --short=12 HEAD): $have changes to files it has, $missing to files it lacks (counted per patch)"
