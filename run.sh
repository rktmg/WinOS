# $1: "artifact" = APK built by the redesign run, "release" = committed APK with an update from the older one
. ./prep.sh
sudo apt-get install -qy p7zip-full >/dev/null 2>&1; mkdir x; (cd x; 7z x -y ../NextStudio_0.06_win64.exe >/dev/null); E=$(find x -iname 'NextStudio.exe' | head -1); cp "$E" NextStudio.exe
export SHOTS=1 EXTRA_PROGRAMS=NextStudio.exe
if [ "$1" = artifact ]; then winos/scripts/test-android.sh in/out/WinOS.apk .; else winos/scripts/test-android.sh winos/release/WinOS-0.2.0-arm64.apk . winos/release/WinOS-0.1.2-arm64.apk; fi
