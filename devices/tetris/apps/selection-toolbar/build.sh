#!/bin/sh
# Build the selection toolbar app and its framework overlay with the Android SDK: build.sh [OUT_DIR]
# The stubs stand in for the hidden framework classes at compile time; they are not packaged.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
out=${1:-$here/../../../../out/selection-toolbar}
sdk=${ANDROID_HOME:-$HOME/Android/Sdk}
bt=$sdk/build-tools/36.0.0
jar=$sdk/platforms/android-37.1/android.jar
key=${TOOLBAR_KEY:-$here/../../../../vault/keys/selection-toolbar.jks}
rm -rf "$out" && mkdir -p "$out/stubs" "$out/classes"
javac -nowarn -source 8 -target 8 -bootclasspath "$jar" -d "$out/stubs" $(find "$here/stubs" -name '*.java')
javac -nowarn -source 8 -target 8 -bootclasspath "$jar" -cp "$out/stubs" -d "$out/classes" $(find "$here/src" -name '*.java')
"$bt/d8" --min-api 36 --lib "$jar" --classpath "$out/stubs" --output "$out" $(find "$out/classes" -name '*.class')
"$bt/aapt2" link --manifest "$here/AndroidManifest.xml" -I "$jar" -o "$out/unsigned.apk"
python3 -I -c 'import sys, zipfile; zipfile.ZipFile(sys.argv[1], "a").write(sys.argv[2], "classes.dex")' "$out/unsigned.apk" "$out/classes.dex"
"$bt/zipalign" -f -p 4 "$out/unsigned.apk" "$out/aligned.apk"
if [ ! -f "$key" ]; then
    mkdir -p "$(dirname "$key")"
    keytool -genkeypair -keystore "$key" -storepass tetris-toolbar -alias toolbar -keyalg EC -groupname secp256r1 \
        -validity 36500 -dname "CN=tetris selection toolbar" >/dev/null 2>&1
fi
"$bt/apksigner" sign --ks "$key" --ks-pass pass:tetris-toolbar --out "$out/selection-toolbar.apk" "$out/aligned.apk"
# The overlay: resources only.
"$bt/aapt2" compile -o "$out/overlay-res.zip" "$here/overlay/res/values/config.xml"
"$bt/aapt2" link --manifest "$here/overlay/AndroidManifest.xml" -I "$jar" -o "$out/overlay-unsigned.apk" "$out/overlay-res.zip"
"$bt/zipalign" -f -p 4 "$out/overlay-unsigned.apk" "$out/overlay-aligned.apk"
"$bt/apksigner" sign --ks "$key" --ks-pass pass:tetris-toolbar --out "$out/TetrisSelectionToolbarOverlay.apk" "$out/overlay-aligned.apk"
echo "$out/selection-toolbar.apk $out/TetrisSelectionToolbarOverlay.apk"
