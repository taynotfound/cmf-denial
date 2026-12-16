#!/bin/sh
# rec.sh NAME SECONDS vnc-args...   records the phone screen while running one gesture chain
# W: the workspace (demo-edit/work, with phone/p.sh and phone/vnc.py); KEY: the phone's SSH key
W=${W:?set W to demo-edit/work}; K=${KEY:?set KEY to the phone SSH key}
N=$1; D=$2; shift 2
$W/phone/p.sh "rm -f /tmp/$N.mp4; su tay -c 'XDG_RUNTIME_DIR=/run/user/1000 WAYLAND_DISPLAY=wayland-1 timeout -s INT $D wf-recorder -y -g \"0,0 617x1371\" -r 30 -c libx264 -p preset=ultrafast -p crf=16 -f /tmp/$N.mp4' >/tmp/$N.log 2>&1 &"
python3 -I $W/phone/vnc.py "$@"
sleep 1; while $W/phone/p.sh "pgrep -x wf-recorder >/dev/null"; do sleep 0.5; done
scp -i $K -q root@10.77.71.2:/tmp/$N.mp4 $W/rawclips/$N.mp4 && $W/phone/p.sh "rm -f /tmp/$N.mp4"
echo "$N $(ffprobe -v error -show_entries format=duration -of csv=p=0 $W/rawclips/$N.mp4)"
