#!/usr/bin/env bash
# Builds and signs the WinOS APK without Android Studio, Gradle, the SDK manager or the NDK.
# Needs: rust (with rust-src), clang, lld, llvm, aapt2, zipalign, apksigner, javac, dalvik-exchange,
#        libandroid-23-java, python3. See docs/BUILDING.md.
set -euo pipefail
cd "$(dirname "$0")/.."; root="$PWD"; out="$root/target/apk"; jar="${ANDROID_JAR:-/usr/lib/android-sdk/platforms/android-23/android.jar}"
(cd resources/runtime && sha256sum --quiet -c SHA256SUMS) || { echo "Runtime files are missing or changed. See docs/BUILDING.md"; exit 1; }
want="$(cat toolchain/rust-version.txt)"; have="$(rustc -V | cut -d' ' -f2)"
[ "$want" = "$have" ] || echo "Note: built with Rust $have. Release files use $want, so the result will differ."
. scripts/env.sh
cargo build --release -p winos-android --target aarch64-linux-android -Zbuild-std=std,panic_abort
lib=target/aarch64-linux-android/release/libwinos.so
[ -z "${BIONIC_MAPS:-}" ] || python3 scripts/check-symbols.py "$lib" 26 "$BIONIC_MAPS"
# The Vulkan bridge is C (third_party/vortek) and is built against the Android headers.
if [ -z "${BIONIC:-}" ]; then scripts/fetch-bionic.sh target/bionic; BIONIC="$root/target/bionic/libc"; fi
BIONIC="$BIONIC" scripts/build-vkbridge.sh android target/libwinosvk.so
[ -z "${BIONIC_MAPS:-}" ] || python3 scripts/check-symbols.py target/libwinosvk.so 26 "$BIONIC_MAPS"
rm -rf "$out"; mkdir -p "$out"/{gen,classes,res,pkg/lib/arm64-v8a,pkg/assets/runtime}
aapt2 compile --dir android/res -o "$out/res.zip"
aapt2 link -I "$jar" --manifest android/AndroidManifest.xml --java "$out/gen" --min-sdk-version 26 --target-sdk-version 28 -o "$out/base.apk" "$out/res.zip"
javac -nowarn -source 8 -target 8 -bootclasspath "$jar" -d "$out/classes" $(find android/java "$out/gen" -name '*.java') 2>&1 | grep -vE 'Picked up|warning: \[options\]|^[0-9]+ warnings?$|^Note:' || true
[ -f "$out/classes/com/winosapp/MainActivity.class" ] || { echo "javac failed"; exit 1; }
dalvik-exchange --dex --min-sdk-version=26 --output="$out/pkg/classes.dex" "$out/classes" 2>&1 | grep -v 'Picked up' || true
llvm-strip --strip-unneeded -o "$out/pkg/lib/arm64-v8a/libwinos.so" "$lib"
cp target/libwinosvk.so "$out/pkg/lib/arm64-v8a/"
cp resources/runtime/*.tzst resources/runtime/*.json resources/runtime/*.box64rc "$out/pkg/assets/runtime/"
cp -r third_party/licenses "$out/pkg/assets/licenses"; cp docs/LICENSES.md LICENSE "$out/pkg/assets/licenses/"
cp "$out/base.apk" "$out/raw.apk"
# Runtime archives are already compressed and are read in place, so everything stays uncompressed.
(cd "$out/pkg" && python3 - "$out/raw.apk" <<'P'
import os, sys, zipfile
with zipfile.ZipFile(sys.argv[1], "a") as z:
    for base, _, files in sorted(os.walk(".")):
        for f in sorted(files):
            p = os.path.normpath(os.path.join(base, f))
            i = zipfile.ZipInfo(p, (2026, 1, 1, 0, 0, 0)); i.external_attr = 0o644 << 16
            i.compress_type = zipfile.ZIP_DEFLATED if p == "classes.dex" or p.startswith("assets/licenses/") else zipfile.ZIP_STORED
            z.writestr(i, open(p, "rb").read())
P
)
zipalign -P 16 -f 4 "$out/raw.apk" "$out/aligned.apk" 2>/dev/null || zipalign -p -f 4 "$out/raw.apk" "$out/aligned.apk"
key="${WINOS_KEYSTORE:-$root/android/winos-dev.keystore}"
pass="${key%.*}.password"   # git-ignored, next to the key
if [ -z "${WINOS_KEYPASS:-}" ]; then
  if [ ! -f "$key" ]; then (umask 077; head -c 24 /dev/urandom | od -An -tx1 | tr -d ' \n' > "$pass"); fi
  [ -f "$pass" ] || { echo "Set WINOS_KEYPASS to the password of $key" >&2; exit 1; }
  WINOS_KEYPASS="$(cat "$pass")"
fi
export WINOS_KEYPASS
[ -f "$key" ] || keytool -genkeypair -keystore "$key" -storepass:env WINOS_KEYPASS -keypass:env WINOS_KEYPASS -alias winos -keyalg RSA -keysize 3072 -validity 10000 -dname "CN=WinOS development" 2>/dev/null
apksigner sign --ks "$key" --ks-pass env:WINOS_KEYPASS --min-sdk-version 26 --out "$out/WinOS.apk" "$out/aligned.apk"
apksigner verify --min-sdk-version 26 --print-certs "$out/WinOS.apk" | head -2
ls -la "$out/WinOS.apk"
