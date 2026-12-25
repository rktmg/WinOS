N=$PWD/winos/release/WinOS-0.3.0-modern-test-arm64.apk
. ./prep.sh
shot() { python3 -c "
import base64, io, sys; from PIL import Image
i = Image.open('$2').convert('RGB'); i.thumbnail((900, 620)); b = io.BytesIO(); i.save(b, 'JPEG', quality=70); print('SHOT $1', base64.b64encode(b.getvalue()).decode())"; }
sudo apt-get install -qy p7zip-full >/dev/null 2>&1; mkdir x; (cd x; 7z x -y ../NextStudio_0.06_win64.exe >/dev/null); E=$(find x -iname 'NextStudio.exe' | head -1); cp "$E" NextStudio.exe
cp debug-android.sh winos/scripts/; export SHOTS=1 EXTRA_PROGRAMS=NextStudio.exe; bash winos/scripts/debug-android.sh $N .
