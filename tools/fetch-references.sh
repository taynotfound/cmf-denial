#!/bin/sh
# Clone every reference tree at the commit pinned in docs/RESEARCH-baseline.md into refs/.
# Large trees (linux-perpetua, MT6878-Mainline/linux) are cloned blobless; pass --full for full clones.
# Usage: tools/fetch-references.sh [--full] [NAME...]
set -eu
cd "$(dirname "$0")/.."
mkdir -p refs
filter=--filter=blob:none
[ "${1:-}" = --full ] && { filter=; shift; }

# name  url  branch  commit
refs='
denial              https://github.com/denialwm/denial.git                       main               b71fe87a53f8
linux-perpetua      https://github.com/denialwm/linux-perpetua.git               perpetua/v7.3      0c4e7e76fc3d
phonewave           https://github.com/denialwm/phonewave.git                    main               7fc169f5ae50
cmf-mainline        https://github.com/rajmahavir/cmf-mainline.git               main               7cba92cd4b94
mt6878-linux        https://github.com/MT6878-Mainline/linux.git                 postmarketOS/v7.2  12f2e9f040d0
tetris-pmaports     https://github.com/xxxvik-xakerxxx/nothing-tetris-pmaports.git main             a8e7b4fe46df
titan2-tools        https://github.com/Serlk/titan2-tools.git                    main               d3f83853e8f0
titan2-docs         https://github.com/Serlk/titan2-docs.git                     main               c5efd47f5de3
lplk                https://github.com/MT6878-Mainline/lplk.git                  main               b3d705d4e39a
'

echo "$refs" | while read -r name url branch commit; do
    [ -n "$name" ] || continue
    if [ $# -gt 0 ]; then
        case " $* " in *" $name "*) ;; *) continue ;; esac
    fi
    dir=refs/$name
    if [ ! -d "$dir/.git" ]; then
        echo ">> $name: cloning $branch"
        git clone -q $filter --single-branch -b "$branch" "$url" "$dir"
    else
        echo ">> $name: fetching $branch"
        git -C "$dir" fetch -q origin "$branch"
    fi
    if git -C "$dir" cat-file -e "$commit^{commit}" 2>/dev/null; then
        git -C "$dir" -c advice.detachedHead=false checkout -q "$commit"
        echo "   at $(git -C "$dir" rev-parse --short=12 HEAD)"
    else
        echo "   pinned $commit not found, staying at $(git -C "$dir" rev-parse --short=12 HEAD)" >&2
    fi
done
