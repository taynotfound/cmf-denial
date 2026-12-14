#!/bin/sh
# Build on the phone (one small C file): sh build.sh [PREFIX]
set -e
cd "$(dirname "$0")"
gcc -O2 -Wall -Wextra -Wno-unused-parameter -Wno-missing-field-initializers -o tetris-pad tetris-pad.c \
    $(pkg-config --cflags --libs x11 xi xfixes cairo cairo-xlib) -lm
P=${1:-/usr/local}
install -m 755 tetris-pad $P/bin/tetris-pad
install -Dm 644 tetris-pad.service /etc/systemd/user/tetris-pad.service
install -Dm 644 tetris-pad.desktop /usr/local/share/applications/tetris-pad.desktop
