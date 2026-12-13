#!/bin/sh
# Bring-up test: power the front GC16B3C and read its chip ID (expect 0x16 0xb3).
# Needs cmf_cam_mclk.ko loaded first (MCLK 24 MHz on pin 96), libgpiod and i2c-tools.
# Pins from the stock device tree: DOVDD GPIO23, AVDD GPIO19, DVDD GPIO20, reset GPIO24.
set -e
G="gpioset -c gpiochip0 -z"
step() { $G "$@"; sleep 0.01; pkill -x gpioset; }
step 24=0 23=1
step 24=0 23=1 20=1
step 24=0 23=1 20=1 19=1
$G 24=1 23=1 20=1 19=1
sleep 0.05
i2ctransfer -y 4 w2@0x10 0x03 0xf0 r2
