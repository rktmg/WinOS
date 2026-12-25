. ./prep.sh
command -v rustup >/dev/null || { curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal >/dev/null; . ~/.cargo/env; }
cd winos; r=$(cat toolchain/rust-version.txt); rustup toolchain install $r --profile minimal >/dev/null 2>&1; rustup default $r >/dev/null 2>&1; cargo build -q --release --locked -p winos-dev; cd ..
sudo install -d -o $USER /data/data/com.winosapp; N=winos/release/WinOS-0.3.0-modern-test-arm64.apk; D=$PWD/winos/target/release/winos-dev
shot() { python3 -c "
import base64, io, sys; from PIL import Image
i = Image.open('$2').convert('RGB'); i.thumbnail((900, 620)); b = io.BytesIO(); i.save(b, 'JPEG', quality=70); print('SHOT $1', base64.b64encode(b.getvalue()).decode())"; }
sudo apt-get install -qy p7zip-full >/dev/null 2>&1; mkdir x; (cd x; 7z x -y ../NextStudio_0.06_win64.exe >/dev/null); E=$(find x -iname 'NextStudio.exe' | head -1); cp "$E" NextStudio.exe
WINOS_ASSETS=$N $D setup | tail -1; mkdir -p shots; bad=0

export WINOS_ASSETS=$N; steps=$(for i in $(seq 12); do echo "corner:150,-90 wait:1200 windows corner:-150,90 wait:1200 windows"; done)
for m in 0 1; do echo "RESIZE modern=$m"; WINOS_MODERN=$m $D tool notepad wait:3000 windows $steps button:close wait:3000 2>&1 | grep -a 'window ' | grep -o 'rect.*\|Rect.*' ; done
cp debug-android.sh winos/scripts/; export SHOTS=1; bash winos/scripts/debug-android.sh $N .
