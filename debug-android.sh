#!/usr/bin/env bash
# Installs an APK in real Android (redroid) on an ARM64 Linux computer and opens Windows programs through the interface.
# usage: test-android.sh WinOS.apk FOLDER_WITH_TEST_PROGRAMS [older.apk]   Needs Docker, gcc, sudo and the binder module.
# EXTRA_PROGRAMS: names of more programs in that folder.
# The container has no SELinux and no system-call filter, so the filter for apps is added here (tests/android).
set -uo pipefail
apk="$(realpath "$1")"; w="$(realpath "$2")"; old="${3:+$(realpath "$3")}"; cd "$(dirname "$0")/.."
image="${REDROID:-redroid/redroid:15.0.0_64only-latest}"; F=/data/data/com.winosapp/files; bin=$F/rootfs/usr/local/bin; tmp="$(mktemp -d)"; failed=0; old_v="$(basename "$old" | sed 's/WinOS-\(.*\)-arm64.apk/\1/')"
s() { sudo docker exec droid sh -c "$1"; }
tap() { s "input tap $1 $2"; sleep "${3:-1.5}"; }
shot() { s 'screencap -p /data/local/tmp/s.png'; sudo docker cp -q droid:/data/local/tmp/s.png "$tmp/s.png"; sudo chmod 644 "$tmp/s.png"
  [ -z "${SHOTS:-}" ] || python3 -c "
import base64, io; from PIL import Image
i = Image.open('$tmp/s.png').convert('RGB'); i.thumbnail((620, 620)); b = io.BytesIO(); i.save(b, 'JPEG', quality=60); print('SHOT $1', base64.b64encode(b.getvalue()).decode())"; }
state() { s "cat $F/winos.json" | python3 -c "import json,sys; s=json.load(sys.stdin); print($1)" 2>/dev/null; }
check() { if [ "$2" = "$3" ]; then echo "ok   $1"; else failed=1; echo "FAIL $1: wanted '$2', got '$3'"; state "s.get('start_check'), s['activity'][:4]"; s "tail -20 $F/logs/last-run.log"
  [ -z "${GITHUB_ACTIONS:-}" ] || echo "::error title=Android::$1: wanted '$2', got '$3'"; fi; }
until_() { local i; for i in $(seq "$1"); do [ "$(state "$2")" = True ] && return 0; sleep 1; done; return 1; }
# Width of Wine's title buttons in the registry, and whether WinOS keeps a record of older values.
look() { s "sync; grep -a '^\"CaptionWidth' $F/envs/main/prefix/user.reg | tr -cd 0-9; echo; [ -e $F/envs/main/window-look.json ] && echo yes || echo no" | tr '\n' ' ' | sed 's/ $//'; }
install() { sudo docker cp -q "$1" droid:/data/local/tmp/w.apk; s 'pm install -r /data/local/tmp/w.apk'; }
open() { s 'am start -W -n com.winosapp/.MainActivity >/dev/null'; sleep 4; }
stop() { s 'am force-stop com.winosapp; for p in $(ls /proc | grep -E "^[0-9]+$"); do case "$(readlink /proc/$p/exe)" in */bin/box64*) kill -9 $p;; esac; done'; sleep 1; }

sudo modprobe binder_linux devices=binder,hwbinder,vndbinder
for m in ip_tables iptable_{filter,nat,mangle,raw} ip6_tables ip6table_{filter,nat,mangle,raw}; do sudo modprobe $m 2>/dev/null; done
sudo docker rm -f droid >/dev/null 2>&1
sudo docker run -d --privileged --name droid "$image" androidboot.redroid_width=1080 androidboot.redroid_height=2340 androidboot.redroid_dpi=440 androidboot.redroid_gpu_mode=guest androidboot.use_memfd=1 >/dev/null || exit 1
for i in $(seq 60); do [ "$(s 'getprop sys.boot_completed' 2>/dev/null)" = 1 ] && break; sleep 3; done
echo "Android $(s 'getprop ro.build.version.release') $(s 'getprop ro.product.cpu.abilist')"; s 'settings put secure immersive_mode_confirmations confirmed'

if [ -n "$old" ]; then
  install "$old"; open; tap ${OLD_SETUP:-330 1142} 0; until_ 120 "len(s['activity'])>0"; stop
  s "echo keep > $F/envs/main/prefix/drive_c/mine.txt; mkdir -p $F/shared; echo keep > $F/shared/mine.txt"
  install "$apk"; open; tap 670 190 3; tap 400 1880 0; until_ 120 "s.get('start_check') is not None"; shot updated
  check "update keeps files, environment and settings" "keep keep 1" "$(s "cat $F/envs/main/prefix/drive_c/mine.txt $F/shared/mine.txt" | tr '\n' ' ')$(state "len(s['envs'])")"
  check "after an update the window appearance is off and unchanged" "False 18 no" "$(state "s['settings'].get('modern_windows', False)") $(look)"
  check "an existing installation gets the Wine correction" "ebe29090" "$(s "sync; xxd -s 0x75d0 -l 4 -p $F/rootfs/opt/wine/lib/wine/x86_64-unix/winealsa.so")"
  stop; s 'pm uninstall com.winosapp >/dev/null'
fi
install "$apk"; open; shot first; tap 330 1142 0; until_ 300 "s.get('start_check') is not None or not s['activity'][0]['ok']"; sleep 2; shot setup
check "setup opens a real Windows program" "True" "$(state "s['start_check']['ok']")"; state "s['start_check']['text']"

pick() { stop; s 'rm -f /sdcard/Download/*; mkdir -p /sdcard/Download'; sudo docker cp -q "$w/$1" droid:/data/local/tmp/p.exe; s "cp /data/local/tmp/p.exe /sdcard/Download/$1"
  open; tap 507 2134; tap 540 815 4; tap 76 132 2; tap 272 604 4; tap 295 906 4; tap 247 1925 "$2"; shot "$1"; }
running() { s 'ps -A -o NAME' | grep -c "^$1"; }

picks() { stop; s 'rm -f /sdcard/Download/*; mkdir -p /sdcard/Download'; sudo docker cp -q "$w/$1" droid:/data/local/tmp/p.exe; s "cp /data/local/tmp/p.exe /sdcard/Download/$1"
  open; shot "$2-a-open"; tap 507 2134; shot "$2-b-add"; tap 540 815 4; shot "$2-c-browse"; tap 76 132 2; shot "$2-d-drawer"; tap 272 604 4; shot "$2-e-downloads"; tap 295 906 4; shot "$2-f-file"; tap 247 1925 12; shot "$2-g-run"
  echo "RESULT $2 $1 running=$(running "$1") files=$(s 'ls /sdcard/Download' | tr '\n' ' ')"; s 'dumpsys window | grep -E "mCurrentFocus|mFocusedApp"; dumpsys window displays | grep -oE "mCurrentRotation=[A-Z_0-9]*|mUserRotation=[A-Z_0-9]*" | head -2'; state "[x['text'] for x in s['activity'][:3]]"; }
R=$F/shared/caption-result.txt
switch() { stop; open; tap 771 2134; tap 540 430; tap 900 1041 2; }
touch() { tap "$1" 84 2; s "tail -1 $R" | grep -o 'clicked=[A-Z]*' | tail -1; }
stop; s "sed 's/\"pointer\": *\"trackpad\"/\"pointer\": \"direct\"/' $F/winos.json > /data/local/tmp/j; cat /data/local/tmp/j > $F/winos.json"
pick caption64.exe 12; echo "OFF $(look) $(touch 1280)"; shot off-touched; picks test32.exe off
pick caption64.exe 12; echo "OFF3 $(touch 1255) $(touch 1240) $(touch 1300)"; shot off3-touched; picks test32.exe off3
switch; pick caption64.exe 12; echo "ON0"; picks test32.exe on0
pick caption64.exe 12; echo "ON $(look) $(touch 1270) $(touch 1221) $(touch 1293)"; shot on-touched; picks test32.exe on
picks test32.exe on2
sudo docker rm -f droid >/dev/null; exit 0
