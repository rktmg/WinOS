. ./prep.sh
sudo apt-get install -qy p7zip-full >/dev/null 2>&1; mkdir x; (cd x; 7z x -y ../NextStudio_0.06_win64.exe >/dev/null); E=$(find x -iname 'NextStudio.exe' | head -1); cp "$E" NextStudio.exe
$D setup | tail -1
$D run NextStudio.exe wait:20000 windows audio click:1240,120 wait:1000 shot:/tmp/r.png | tail -6; shot server /tmp/r.png
export SHOTS=1 EXTRA_PROGRAMS=NextStudio.exe; winos/scripts/test-android.sh winos/release/WinOS-0.1.2-arm64.apk . winos/release/WinOS-0.1.1-arm64.apk
