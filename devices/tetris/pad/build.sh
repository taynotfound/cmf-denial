#!/bin/sh
# Build on the phone (one small C file): sh build.sh [PREFIX]
set -e
cd "$(dirname "$0")"
gcc -O2 -Wall -Wextra -Wno-unused-parameter -Wno-missing-field-initializers -o tetris-pad tetris-pad.c \
    $(pkg-config --cflags --libs x11 xi xfixes cairo cairo-xlib) -lm
gcc -O2 -Wall -Wextra -shared -fPIC -o play-fullscreen.so play-fullscreen.c $(pkg-config --cflags --libs wayland-client) -ldl
P=${1:-/usr/local}
install -m 755 tetris-pad $P/bin/tetris-pad
install -m 755 tetris-play $P/bin/tetris-play
install -Dm 644 -t /usr/local/share/tetris-play labwc/rc.xml labwc/autostart
install -Dm 755 -t $P/lib/tetris-play play-fullscreen.so
install -Dm 644 -t $P/share/applications tetris-play.desktop
