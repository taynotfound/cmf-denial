#!/bin/sh
# Bring-up test: power one camera sensor and read its chip ID. Usage: cam-power.sh front|rear
# Load cmf_cam_mclk.ko first (rear=1 for the rear camera). Needs libgpiod and i2c-tools.
# Pins and order from the stock device tree and Nothing's sensor drivers:
#   front GC16B3C: reset GPIO24, DOVDD 23, DVDD 20, AVDD 19; i2c-4 0x10, ID 0x03f0 = 16 b3
#   rear IMX882:   reset GPIO25, AFVDD 1, AVDD 22, DVDD 21, DOVDD 23; i2c-8 0x1a, ID 0x0016
# gpioset -z holds the lines; each step restarts it with one more line on.
set -e
G="gpioset -c gpiochip0 -z"
step() { $G "$@"; sleep 0.01; pkill -x gpioset; }
case "$1" in
front)
	step 24=0 23=1
	step 24=0 23=1 20=1
	step 24=0 23=1 20=1 19=1
	$G 24=1 23=1 20=1 19=1
	sleep 0.05
	i2ctransfer -y 4 w2@0x10 0x03 0xf0 r2
	;;
rear)
	step 25=0 1=1
	step 25=0 1=1 22=1
	step 25=0 1=1 22=1 21=1
	step 25=0 1=1 22=1 21=1 23=1
	$G 25=1 1=1 22=1 21=1 23=1
	sleep 0.05
	i2ctransfer -y 8 w2@0x1a 0x00 0x16 r2
	;;
*)
	echo "usage: $0 front|rear" >&2
	exit 1
	;;
esac
