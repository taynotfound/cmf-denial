# Source with W set to demo-edit/work: W=$PWD/work . src2/lib.sh
W=${W:?set W to demo-edit/work}; V=$W/phone/v; R=$W/phone/rec.sh; L=$W/phone/launch.sh
HOME_(){ $V swipe 540 2390 540 1500 200 sleep 1.2 tap 540 330 sleep 1.2; }
NOTIFY='su tay -c "DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus gdbus call --session --dest org.freedesktop.Notifications --object-path /org/freedesktop/Notifications --method org.freedesktop.Notifications.Notify Denial 0 \"\" \"CMF Phone 1\" \"Mainline Linux. Denial shell. No Android underneath.\" [] {} 5000" >/dev/null'
sheet(){ out=$1; shift; cd $W/rawclips; for f in "$@"; do ffmpeg -v error -y -i $f.mp4 -vf "fps=2,scale=90:-1,tile=26x1" -frames:v 1 ${f}_s.png; done; if [ $# -gt 1 ]; then ffmpeg -v error -y $(for f in "$@"; do echo -i ${f}_s.png; done) -filter_complex "vstack=inputs=$#" $out.png; else cp ${1}_s.png $out.png; fi; }
