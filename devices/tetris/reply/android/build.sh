#!/bin/sh
# Builds the quick-reply companion APK: build.sh OUT_DIR KEYSTORE (a JKS, password in $TETRIS_APK_PASS or "android").
set -e
SDK=${ANDROID_HOME:-$HOME/Android/Sdk}
BT=$SDK/build-tools/36.0.0
JAR=$SDK/platforms/android-36/android.jar
HERE=$(cd "$(dirname "$0")" && pwd)
OUT=$1; KS=$2; PASS=${TETRIS_APK_PASS:-android}
rm -rf "$OUT/obj" && mkdir -p "$OUT/obj" "$OUT/dex"
javac --release 17 -cp "$JAR" -d "$OUT/obj" $(find "$HERE/src" -name '*.java')
"$BT/d8" --min-api 33 --lib "$JAR" --output "$OUT/dex" $(find "$OUT/obj" -name '*.class')
"$BT/aapt2" link -o "$OUT/base.apk" -I "$JAR" --manifest "$HERE/AndroidManifest.xml" --min-sdk-version 33 --target-sdk-version 36
python3 -I -c "import sys,zipfile; zipfile.ZipFile(sys.argv[1],'a').write(sys.argv[2],'classes.dex')" "$OUT/base.apk" "$OUT/dex/classes.dex"
"$BT/zipalign" -f 4 "$OUT/base.apk" "$OUT/aligned.apk"
[ -f "$KS" ] || keytool -genkeypair -keystore "$KS" -storepass "$PASS" -keypass "$PASS" -alias tetris -keyalg RSA -keysize 2048 -validity 10000 -dname CN=tetris >/dev/null 2>&1
"$BT/apksigner" sign --ks "$KS" --ks-pass "pass:$PASS" --out "$OUT/tetris-reply.apk" "$OUT/aligned.apk"
echo "$OUT/tetris-reply.apk"
