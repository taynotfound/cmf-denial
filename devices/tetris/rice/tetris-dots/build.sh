#!/bin/sh
# Build on the phone (one small C file): sh build.sh [PREFIX]
set -e
cd "$(dirname "$0")"
X=$(find /root/.cargo/registry/src /usr/share -name wlr-layer-shell-unstable-v1.xml 2>/dev/null | head -1)
P=$(dirname "$(find /root/.cargo/registry/src /usr/share -path "*stable/viewporter/viewporter.xml" 2>/dev/null | head -1)")/../..
for x in "$X" $P/staging/fractional-scale/fractional-scale-v1.xml $P/stable/viewporter/viewporter.xml $P/stable/xdg-shell/xdg-shell.xml; do
    n=$(basename "$x" .xml)
    wayland-scanner client-header "$x" $n-client-protocol.h
    wayland-scanner private-code "$x" $n-protocol.c
done
gcc -O2 -Wall -Wextra -Wno-unused-parameter -o tetris-dots tetris-dots.c *-protocol.c \
    $(pkg-config --cflags --libs wayland-client wayland-egl egl glesv2) -lm
install -m 755 tetris-dots ${1:-/usr/local}/bin/tetris-dots
