. ./prep.sh
command -v rustup >/dev/null || { curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal >/dev/null; . ~/.cargo/env; }
cd winos; r=$(cat toolchain/rust-version.txt); rustup toolchain install $r --profile minimal >/dev/null 2>&1; rustup default $r >/dev/null 2>&1; cargo build -q --release --locked -p winos-dev; cd ..
sudo install -d -o $USER /data/data/com.winosapp; N=winos/release/WinOS-0.3.0-modern-test-arm64.apk; D=$PWD/winos/target/release/winos-dev
shot() { python3 -c "
import base64, io, sys; from PIL import Image
i = Image.open('$2').convert('RGB'); i.thumbnail((900, 620)); b = io.BytesIO(); i.save(b, 'JPEG', quality=70); print('SHOT $1', base64.b64encode(b.getvalue()).decode())"; }
sudo apt-get install -qy p7zip-full >/dev/null 2>&1; mkdir x; (cd x; 7z x -y ../NextStudio_0.06_win64.exe >/dev/null); E=$(find x -iname 'NextStudio.exe' | head -1); cp "$E" NextStudio.exe
WINOS_ASSETS=$N $D setup | tail -1; mkdir -p shots; bad=0
export WINOS_ASSETS=$N
for m in 0 1; do echo "STUDIO modern=$m"; WINOS_MODERN=$m $D run $PWD/NextStudio.exe wait:20000 windows corner:-120,-80 wait:3000 windows shot:$PWD/shots/st$m-small.png button:min wait:3000 windows button:min wait:6000 windows button:max wait:6000 windows shot:$PWD/shots/st$m-a.png click:30,705 wait:100 click:30,705 wait:5000 windows shot:$PWD/shots/st$m-b.png button:close wait:6000 windows 2>&1 | grep -a 'window ' | sed 's/^/     /'
for x in small a b; do shot st$m-$x shots/st$m-$x.png; done; done
SHOT_DIR=$PWD/shots WINOS_DEV=$D winos/scripts/test-window-look.sh $N . NextStudio.exe || bad=1
for f in shots/NextStudio*.png shots/notepad-on.png; do shot $(basename $f .png) $f; done
export SHOTS=1 EXTRA_PROGRAMS=NextStudio.exe; winos/scripts/test-android.sh $N . winos/release/WinOS-0.3.0-arm64.apk || bad=1; exit $bad
