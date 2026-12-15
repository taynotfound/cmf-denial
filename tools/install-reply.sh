#!/bin/sh
# Builds and installs quick replies on the phone: the Android app (dev.tetris.reply) and the root helper.
# Notification access for the app is granted separately (see PORTING-cmf.md): it reads every notification.
set -e
TOP=$(cd "$(dirname "$0")/.." && pwd)
HOST=${TETRIS_HOST:-root@10.77.71.2}
SSH="ssh -i $TOP/vault/keys/tetris_ed25519 -o BatchMode=yes"
APK=$("$TOP/devices/tetris/reply/android/build.sh" "$TOP/out/reply" "$TOP/vault/keys/tetris-android.jks" 2>/dev/null | tail -1)
scp -q -i "$TOP/vault/keys/tetris_ed25519" "$APK" "$HOST:/tmp/tetris-reply.apk"
scp -q -i "$TOP/vault/keys/tetris_ed25519" "$TOP/devices/tetris/reply/tetris-reply-helper.py" "$TOP/devices/tetris/reply/tetris-reply.service" "$HOST:/tmp/"
$SSH "$HOST" '
set -e
install -D -m 755 /tmp/tetris-reply-helper.py /usr/local/lib/tetris/tetris-reply-helper.py
install -m 644 /tmp/tetris-reply.service /etc/systemd/system/tetris-reply.service
systemctl daemon-reload; systemctl enable -q tetris-reply.service; systemctl restart tetris-reply.service
sp=$(pgrep -x system_server | head -1)
cp /tmp/tetris-reply.apk /proc/$sp/root/data/local/tmp/tetris-reply.apk
nsenter -t $sp -a /system/bin/sh -c "PATH=/system/bin; pm install -r /data/local/tmp/tetris-reply.apk; rm /data/local/tmp/tetris-reply.apk"
'
