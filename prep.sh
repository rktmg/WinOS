curl -sS https://api.github.com/repos/BaraMGB/NextStudio/releases/tags/v0.06-alpha | python3 -c "
import json,sys
for a in json.load(sys.stdin)['assets']: print(a['name'],a['size'],a['browser_download_url'])" | tee assets.txt
curl -sSfL -o NextStudio_0.06_win64.exe "$(grep -iE 'win.*\.exe' assets.txt | awk '{print $NF}' | head -1)"; ls -l *.exe; sha256sum NextStudio_0.06_win64.exe
command -v rustup >/dev/null || { curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal >/dev/null; . ~/.cargo/env; }
cd winos; r=$(cat toolchain/rust-version.txt); rustup toolchain install $r --profile minimal >/dev/null 2>&1; rustup default $r >/dev/null 2>&1; cargo build -q --release --locked -p winos-dev; cd ..
sudo install -d -o $USER /data/data/com.winosapp; export WINOS_ASSETS=$PWD/winos/release/WinOS-0.1.1-arm64.apk; D=$PWD/winos/target/release/winos-dev
pip install -q pillow --break-system-packages
F=/data/data/com.winosapp/files; P=$F/envs/main/prefix
shot() { python3 -c "
import base64, io, sys; from PIL import Image
i = Image.open('$2').convert('RGB'); i.thumbnail((620, 620)); b = io.BytesIO(); i.save(b, 'JPEG', quality=60); print('SHOT $1', base64.b64encode(b.getvalue()).decode())"; }
R=$F/rootfs
wine_() { # extra env as VAR=val ... -- args ; plain wine inside a running display is not needed for tools
  :; }
