#!/bin/sh
# wallpaper-depth on the CPU: Mesa's lavapipe, private to it, and the GPU's driver hidden. On the
# CMF Phone 1 (PanVK, Mali-G615) its models held the GPU for minutes and the screen froze.
# Idle priority on half the cores, so the desktop stays smooth while a wallpaper is cut out.
export VK_DRIVER_FILES=/usr/lib/wallpaper-depth/lvp_icd.json VK_ICD_FILENAMES=/usr/lib/wallpaper-depth/lvp_icd.json
unset PAN_I_WANT_A_BROKEN_VULKAN_DRIVER
export WALLPAPER_DEPTH_MODELS=/usr/share/wallpaper-depth/models WALLPAPER_DEPTH_CPU=1 LP_NUM_THREADS="${LP_NUM_THREADS:-4}"
# The models stay where upstream installs them; the binary moved, so --models names them (options come before the
# command).
exec chrt -i 0 nice -n 19 /usr/lib/wallpaper-depth/wallpaper-depth --models /usr/share/wallpaper-depth/models "$@"
