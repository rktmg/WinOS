#!/usr/bin/env bash
# Installs an APK in real Android (redroid) on an ARM64 Linux computer and opens Windows programs through the interface.
# usage: test-android.sh WinOS.apk FOLDER_WITH_TEST_PROGRAMS [older.apk]   Needs Docker, gcc, sudo and the binder module.
# EXTRA_PROGRAMS: names of more programs in that folder.
# The container has no SELinux and no system-call filter, so the filter for apps is added here (tests/android).
set -uo pipefail
apk="$(realpath "$1")"; w="$(realpath "$2")"; old="${3:+$(realpath "$3")}"; cd "$(dirname "$0")/.."
image="${REDROID:-redroid/redroid:15.0.0_64only-latest}"; F=/data/data/com.winosapp/files; bin=$F/rootfs/usr/local/bin; tmp="$(mktemp -d)"; failed=0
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
  install "$old"; open; tap ${OLD_SETUP:-316 808} 0; until_ 120 "len(s['activity'])>0"; stop
  s "echo keep > $F/envs/main/prefix/drive_c/mine.txt; mkdir -p $F/shared; echo keep > $F/shared/mine.txt"
  install "$apk"; open; tap 970 2120 2; tap 856 1805 3; tap ${TEST_BUTTON:-400 1704} 0; until_ 120 "s.get('start_check') is not None"; shot updated
  check "update keeps files, environment and settings" "keep keep 1" "$(s "cat $F/envs/main/prefix/drive_c/mine.txt $F/shared/mine.txt" | tr '\n' ' ')$(state "len(s['envs'])")"
  check "an existing installation gets the Wine correction" "ebe29090" "$(s "sync; xxd -s 0x75d0 -l 4 -p $F/rootfs/opt/wine/lib/wine/x86_64-unix/winealsa.so")"
  stop; s 'pm uninstall com.winosapp >/dev/null'
fi
install "$apk"; open; shot first; tap 330 1291 0; until_ 300 "s.get('start_check') is not None or not s['activity'][0]['ok']"; sleep 2; shot setup
check "setup opens a real Windows program" "True" "$(state "s['start_check']['ok']")"; state "s['start_check']['text']"

# Every section in both themes. The app must stay the same process.
pid="$(s 'pidof com.winosapp')"
for night in no yes; do
  s "cmd uimode night $night >/dev/null"; sleep 2
  tap 110 2120; shot "home-$night"; tap 324 2120; shot "apps-$night"; tap 540 2120; shot "add-$night"; tap 757 2120; shot "files-$night"
  tap 970 2120; shot "more-$night"; tap 222 1805; shot "runtime-$night"; s 'input swipe 540 1600 540 300 300'; sleep 1; shot "runtime2-$night"
  tap 970 2120; tap 538 1805; shot "settings-$night"; tap 540 780; shot "graphics-$night"; s 'input keyevent 4'; sleep 1; tap 540 1700; shot "about-$night"; s 'input keyevent 4'; sleep 1
  tap 970 2120; tap 856 1805; shot "diagnostics-$night"; s 'input swipe 540 1600 540 300 300'; sleep 1
done
s 'cmd uimode night no >/dev/null'; sleep 1
check "every section opens in light and dark" "$pid" "$(s 'pidof com.winosapp')"

# From here every guest process runs under Android's own list of allowed system calls.
sed 's/.*/#ifdef __NR_&\n__NR_&,\n#endif/' tests/android/allowed.txt > "$tmp/allowed.h"
gcc -static -nostdlib -ffreestanding -fno-stack-protector -mno-outline-atomics -O1 -DDENY=SECCOMP_RET_KILL_PROCESS -I"$tmp" -o "$tmp/filter" tests/android/filter.c || exit 1
stop; sudo docker cp -q "$tmp/filter" droid:/data/local/tmp/filter
s "cd $bin; u=\$(stat -c %u box64); mv box64 box64.real; cp /data/local/tmp/filter box64; chown \$u:\$u box64; chmod 700 box64"
sudo dmesg -C; t="$(state "s['start_check']['time']")"; open; tap 970 2120 2; tap 856 1805 3; shot diagnostics
tap ${TEST_BUTTON:-400 1704} 0; until_ 120 "s['start_check']['time']!=$t"; sleep 2; shot retest
check "Windows starts under Android's system-call filter" "True True" "$(state "s['start_check']['ok'], s['start_check']['time']!=$t" | tr -d '(),')"
pick() { stop; s 'rm -f /sdcard/Download/*; mkdir -p /sdcard/Download'; sudo docker cp -q "$w/$1" droid:/data/local/tmp/p.exe; s "cp /data/local/tmp/p.exe /sdcard/Download/$1"
  open; tap 540 2120; tap 540 705 4; tap 76 132 2; tap 272 604 4; tap 295 906 4; tap 270 1813 "$2"; shot "$1"; }
running() { s 'ps -A -o NAME' | grep -c "^$1"; }
for p in test64.exe test32.exe audiocaps64.exe ${EXTRA_PROGRAMS:-}; do pick $p 20; check "$p from Downloads opens and stays open" "1 True" "$(running $p) $(state "s['activity'][0]['text'].startswith('Started')")"; done
pick missingdll.exe 15; check "a missing library is named" "True" "$(state "'nothere.dll is missing' in s['activity'][0]['text']")"
check "no system call was refused" "0" "$(sudo dmesg | grep -c 'type=1326')"
[ "$failed" = 0 ] || s 'logcat -d -t 80 "*:W"' | cut -c1-200
sudo docker rm -f droid >/dev/null; rm -rf "$tmp"; exit "$failed"
