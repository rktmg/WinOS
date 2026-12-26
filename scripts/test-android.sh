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
import base64, io
try:
    from PIL import Image
    i = Image.open('$tmp/s.png').convert('RGB'); i.thumbnail((620, 620)); b = io.BytesIO(); i.save(b, 'JPEG', quality=60); b = b.getvalue()
except ImportError:
    b = open('$tmp/s.png', 'rb').read()
print('SHOT $1', base64.b64encode(b).decode())"; }
state() { s "cat $F/winos.json" | python3 -c "import json,sys; s=json.load(sys.stdin); print($1)" 2>/dev/null; }
check() { if [ "$2" = "$3" ]; then echo "ok   $1"; else failed=1; echo "FAIL $1: wanted '$2', got '$3'"; SHOTS=1 shot "failed_$(tr -cd 'a-z0-9 ' <<<"$1" | tr ' ' _)"; state "s.get('start_check'), s['activity'][:4]"; s "tail -20 $F/logs/last-run.log"
  [ -z "${GITHUB_ACTIONS:-}" ] || echo "::error title=Android::$1: wanted '$2', got '$3'"; fi; }
until_() { local i; for i in $(seq "$1"); do [ "$(state "$2")" = True ] && return 0; sleep 1; done; return 1; }
# Width of Wine's title buttons in the registry, and whether WinOS keeps a record of older values.
look() { s "sync; grep -a '^\"CaptionWidth' $F/envs/main/prefix/user.reg | tr -cd 0-9; echo; [ -e $F/envs/main/window-look.json ] && echo yes || echo no" | tr '\n' ' ' | sed 's/ $//'; }
install() { sudo docker cp -q "$1" droid:/data/local/tmp/w.apk; s 'pm install -r /data/local/tmp/w.apk'; }
open() { s 'am start -W -n com.winosapp/.MainActivity >/dev/null'; sleep 4; }
stop() { s 'am force-stop com.android.documentsui; am force-stop com.winosapp; for p in $(ls /proc | grep -E "^[0-9]+$"); do case "$(readlink /proc/$p/exe)" in */bin/box64*) kill -9 $p;; esac; done'; sleep 1; }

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

# Every section in both themes. The app must stay the same process.
pid="$(s 'pidof com.winosapp')"
close() { tap 992 143; }
for night in no yes; do
  s "cmd uimode night $night >/dev/null"; sleep 2; shot "desktop-$night"
  tap 320 2134; shot "apps-$night"; tap 440 2134; shot "add-$night"; tap 562 2134; shot "files-$night"
  tap 684 2134; shot "settings-$night"; tap 540 1112; shot "graphics-$night"; s 'input keyevent 4'; sleep 1; close
  tap 410 190; shot "runtime-$night"; s 'input swipe 540 1600 540 500 300'; sleep 1; shot "runtime2-$night"; close
  tap 670 190; shot "diagnostics-$night"; close
  tap 75 2134; shot "start-$night"; s 'input keyevent 4'; sleep 1; tap 1000 2134; shot "clock-$night"; s 'input keyevent 4'; sleep 1
done
s 'cmd uimode night no >/dev/null'; sleep 1
check "every section opens in light and dark" "$pid" "$(s 'pidof com.winosapp')"

# The desktop on a phone that is turned while windows are open, and choices that must last. Positions for landscape are
# the same with the navigation bar below and beside the desktop.
turn() { s "settings put system accelerometer_rotation 0; settings put system user_rotation $1"; sleep 4; }
size() { SHOTS= shot "$1"; python3 -c "import struct; print(*struct.unpack('>II', open('$tmp/s.png','rb').read()[16:24]))"; }
hold() { s "input swipe $1 $2 $1 $2 900"; sleep 1.5; }
desk() { state "s['settings']['desktop']$1"; }
tap 562 2134; tap 684 2134; turn 1
check "landscape: the display turns and WinOS keeps running" "2340 1080 $pid" "$(size landscape-windows) $(s 'pidof com.winosapp')"
turn 0; shot portrait-again; close; close; turn 1; shot landscape
hold 180 190; shot landscape-menu; tap 220 575
check "landscape: a long press hides a shortcut" "['files']" "$(desk "['hidden']")"
turn 0; check "portrait again: same process and nothing lost" "1080 2340 $pid ['files']" "$(size portrait-hidden) $(s 'pidof com.winosapp') $(desk "['hidden']")"
stop; open; tap 684 2134; tap 540 605; shot desktop-settings; check "after a restart the shortcut is still hidden" "['files']" "$(desk "['hidden']")"
tap 953 1257; tap 762 1400; tap 671 496; tap 919 692; shot taskbar-names
check "Settings brings it back and shows names in the taskbar" "[] True" "$(desk "['hidden']") $(desk "['labels']")"
tap 919 692; close; tap 160 435; stop; open; shot dashboard-folded
check "the Dashboard stays collapsed after a restart" "True False" "$(desk "['collapsed']") $(desk "['labels']")"
tap 160 435; check "and opens again" "False" "$(desk "['collapsed']")"

# From here every guest process runs under Android's own list of allowed system calls.
sed 's/.*/#ifdef __NR_&\n__NR_&,\n#endif/' tests/android/allowed.txt > "$tmp/allowed.h"
gcc -static -nostdlib -ffreestanding -fno-stack-protector -mno-outline-atomics -O1 -DDENY=SECCOMP_RET_KILL_PROCESS -I"$tmp" -o "$tmp/filter" tests/android/filter.c || exit 1
stop; sudo docker cp -q "$tmp/filter" droid:/data/local/tmp/filter
s "cd $bin; u=\$(stat -c %u box64); mv box64 box64.real; cp /data/local/tmp/filter box64; chown \$u:\$u box64; chmod 700 box64"
sudo dmesg -C; t="$(state "s['start_check']['time']")"; open; tap 670 190 3; shot diagnostics
tap 400 1880 0; until_ 120 "s['start_check']['time']!=$t"; sleep 2; shot retest
check "Windows starts under Android's system-call filter" "True True" "$(state "s['start_check']['ok'], s['start_check']['time']!=$t" | tr -d '(),')"
# Opens one program through the interface: pick NAME SECONDS [FILE]. Android's file picker keeps showing deleted files, newest
# first, so a program that is opened again needs a new NAME; otherwise the tap hits a file that is gone.
pick() { stop; s "rm -f /sdcard/Download/* $F/shared/caption-result.txt; mkdir -p /sdcard/Download"; sudo docker cp -q "$w/${3:-$1}" droid:/data/local/tmp/p.exe; s "cp /data/local/tmp/p.exe /sdcard/Download/$1"
  open; tap 440 2134; tap 540 815 4; tap 76 132 2; tap 272 604 4; tap 295 906 4; tap 247 1925 "$2"; shot "$1"; }
running() { s 'ps -A -o NAME' | grep -c "^$1"; }
for p in test64.exe test32.exe audiocaps64.exe ${EXTRA_PROGRAMS:-}; do pick $p 20; check "$p from Downloads opens and stays open" "1 True" "$(running $p) $(state "s['activity'][0]['text'].startswith('Started')")"; done
pick missingdll.exe 15; check "a missing library is named" "True" "$(state "'nothere.dll is missing' in s['activity'][0]['text']")"
# "Modern Window Appearance", turned on and off in Settings, with a finger on the title buttons.
if [ -f "$w/caption64.exe" ]; then
  R=$F/shared/caption-result.txt
  switch() { stop; open; tap 684 2134; tap 540 430; tap 900 1041 2; shot "look-$1"; }
  touch() { s "tail -1 $R" >/dev/null; tap "$1" 84 2; s "tail -1 $R" | grep -o 'clicked=[A-Z]*' | tail -1; }
  stop; s "sed 's/\"pointer\": *\"trackpad\"/\"pointer\": \"direct\"/' $F/winos.json > /data/local/tmp/j; cat /data/local/tmp/j > $F/winos.json"
  pick caption64.exe 12
  check "off: the edge of Maximize closes the window, as in 0.3.0" "18 no clicked=CLOSE" "$(look) $(touch 1280)"; shot caption-off
  switch on; check "the switch changes the registry and keeps a record" "True 25 yes" "$(state "s['settings']['modern_windows']") $(look)"
  pick caption-on.exe 12 caption64.exe
  check "on: touching each title button does what it shows" "total 0 clicked=MAX clicked=MIN clicked=CLOSE" "$(s "tail -1 $R" | grep -o 'total -\?[0-9]*') $(touch 1270) $(touch 1221) $(touch 1293)"
  pick test32-on.exe 12 test32.exe; check "on: a 32-bit program opens and stays open" "1" "$(running test32-on.exe)"
  s 'cmd uimode night yes >/dev/null'; stop; open; tap 684 2134; tap 540 430; shot look-on-dark
  pick test64-on.exe 12 test64.exe; s 'cmd uimode night no >/dev/null'; check "on, dark theme: a 64-bit program opens and stays open" "1" "$(running test64-on.exe)"
  if [ -f "$w/NextStudio.exe" ]; then pick studio-on.exe 25 NextStudio.exe; check "on: NextStudio opens and stays open" "1" "$(running studio-on.exe)"; fi
  switch off; check "switching off restores the registry and removes the record" "False 18 no" "$(state "s['settings']['modern_windows']") $(look)"
fi

# Backup, restore, reset and Cancel, with a file of over 1 GB that is mostly a hole. Positions are for 1080x2340.
E=$F/envs; B=$F/backups; D=/sdcard/Download; C=$E/main/prefix/drive_c; U="$(s "stat -c %u:%g $F/winos.json")"
said() { state "s['activity'][0]['text']"; }
# Every file with its hash, and mode and size of everything. Drive letters are made again at every start.
all() { s "cd $E/$1 && { find prefix home -path prefix/dosdevices -prune -o -type f -print0 | sort -z | xargs -0 sha256sum; find prefix home -path prefix/dosdevices -prune -o -type d -print0 | sort -z | xargs -0 stat -c '%a %n'
  find prefix home -path prefix/dosdevices -prune -o -type f -print0 | sort -z | xargs -0 stat -c '%a %s %n'; }" > "$tmp/$2"; }
mine() { s "cd $E/$1/prefix/drive_c 2>/dev/null && find Folder* users/xuser/Documents/Work -type f -print0 2>/dev/null | sort -z | xargs -0 -r sha256sum" | sha256sum | cut -c1-16; }
hidden() { s "ls -A $E | grep '^[.]'; ls $B 2>/dev/null | grep part"; }
app_() { s "mkdir -p '$C/Program Files/Test App'; echo x > '$C/Program Files/Test App/app.exe'; chown -R $U '$C/Program Files/Test App'"; }
has_app() { s "[ -e '$C/Program Files/Test App/app.exe' ] && echo old || echo new"; }
runtime() { stop; open; tap 410 190 2; }
menu() { runtime; tap 936 1518; tap "$1" "$2" "${3:-0}"; }   # the menu of the main environment
backup() { menu 718 1686; }
reset() { menu 700 1906 3; }
# Does something in the container as soon as a file or folder appears.
when() { s "i=0; while ! ls -d $1 >/dev/null 2>&1 && [ \$i -lt 1500 ]; do i=\$((i+1)); sleep 0.02; done; $2"; }
STOP='input tap 766 1364'; KILL='am force-stop com.winosapp'
# Android's own file picker, opened by WinOS. The newest file is the first one. Deleted files stay in its list, so every
# file gets a new name.
k=0; choose() { k=$((k+1)); s "cp ${1:-$(newest)} $D/restore-$k.tar.gz"; runtime; tap 822 1854 4; tap 76 132 2; tap 272 604 4; tap 295 906 0; }
save() { tap 918 2141 "${1:-10}"; }
newest() { s "ls -t $B/*.tar.gz | head -1"; }
sum() { s "sha256sum '$1'" | cut -c1-64; }

stop; s "rm -rf $D/*; mkdir -p '$C/users/xuser/Documents/Work/empty folder'; cd $C; for i in \$(seq -w 1 24); do mkdir 'Folder '\$i; echo \$i > 'Folder '\$i/a.txt; done
  cd users/xuser/Documents/Work; echo 'मेरो काम' > 'नोट.txt'; : > empty.txt; echo 1 > private.txt; chmod 640 private.txt
  dd if=/dev/urandom of=large.bin bs=1048576 count=1 seek=1100 2>/dev/null; dd if=/dev/urandom of=large.bin bs=1048576 count=1 conv=notrunc 2>/dev/null; chown -R $U $C"; app_
all main before; m="$(mine main)"; echo "     $(grep -c . "$tmp/before") lines, large file: $(s "du -h $C/users/xuser/Documents/Work/large.bin; stat -c %s $C/users/xuser/Documents/Work/large.bin" | tr '\n' ' ')"
same() { all "$1" now; cmp -s "$tmp/before" "$tmp/now" && echo same || { diff "$tmp/before" "$tmp/now" | head -5 >&2; echo different; }; }

backup; when "$B/*.part" "sleep 1; $STOP"; until_ 20 "'backup' in s['activity'][0]['text']"
check "backup: Cancel leaves no file and changes nothing" "Creating backup: Cancelled. No backup was saved,,same" "$(said),$(s "ls $B"),$(same main)"
backup; when "$B/*.part" "sleep 1; $KILL"; part="$(hidden | wc -l)"; open
check "backup: killed in the middle, the next start cleans up" "1,,same" "$part,$(hidden),$(same main)"
backup; until_ 200 "s['activity'][0]['text'].startswith('Created and checked a backup')"; check "backup: a complete one is made and checked" "Created and checked a backup of,1" "$(said | grep -o '^Created and checked a backup of'),$(s "ls $B" | wc -l)"
sleep 4; shot save; save; n="$(basename "$(newest)")"
check "backup: the copy saved with Android's file picker is identical" "$(sum "$(newest)")" "$(sum "$D/$n")"
s "cp $(newest) /data/local/tmp/damaged; printf damage | dd of=/data/local/tmp/damaged bs=1 seek=50000000 conv=notrunc 2>/dev/null"
envs() { state "len(s['envs'])"; }
choose /data/local/tmp/damaged; until_ 120 "s['activity'][0]['text'].startswith('Restoring backup')"
check "restore: a damaged backup is refused and nothing changes" "damaged 1  same" "$(said | grep -o damaged | head -1) $(envs) $(hidden) $(same main)"; shot damaged; s "rm /data/local/tmp/damaged"
choose; when "$E/.restore" "sleep 0.5; $STOP"; until_ 30 "'Cancelled' in s['activity'][0]['text']"
check "restore: Cancel changes nothing" "Restoring backup: Cancelled 1  same" "$(said | grep -o '^Restoring backup: Cancelled') $(envs) $(hidden) $(same main)"
choose; when "$E/.restore" "sleep 0.5; $KILL"; part="$(hidden)"; open; sleep 3
check "restore: killed in the middle, the next start cleans up" ".restore 1  same" "$part $(envs) $(hidden) $(same main)"
choose; until_ 200 "len(s['envs'])==2"; sleep 2; stop
check "restore: every file has the same hash, size and mode" "Restored a backup 2 same same" "$(said) $(envs) $(same restored) $(same main)"
check "restore: the hole of the large file takes no space" "True" "$([ "$(s "du -k $E/restored/prefix/drive_c/users/xuser/Documents/Work/large.bin" | cut -f1)" -lt 10000 ] && echo True)"
# Opens test64.exe of an environment: the program used last is the first one on the desktop.
launch() { stop; s "cat $F/winos.json" | python3 -c "
import json, sys, time; s = json.load(sys.stdin)
next(a for a in s['apps'] if a['env_id'] == '$1' and a['path'].endswith('test64.exe'))['last_run'] = int(time.time()) + 10**7; json.dump(s, sys.stdout)" > "$tmp/j"
  sudo docker cp -q "$tmp/j" droid:/data/local/tmp/j; s "cat /data/local/tmp/j > $F/winos.json"; open; tap 928 185 0; sleep 25; shot "in-$1"
  [ -n "$(s 'pidof com.winosapp')" ] || s "dumpsys activity exit-info com.winosapp | head -14; logcat -b crash -d -t 60" >&2
  s "for p in \$(ps -A -o PID,NAME | grep 'test64.exe' | awk '{print \$1}'); do tr '\\0' '\\n' < /proc/\$p/environ | grep '^WINEPREFIX='; done" | sort -u; }
check "restore: a Windows program runs in the restored environment" "WINEPREFIX=$E/restored/prefix" "$(launch restored)"

stop; reset; shot reset; tap 766 2080 2; reset; tap 724 316; tap 312 2080 3; shot erase
check "reset: Cancel, or erasing without the switch, does nothing" "old $m " "$(has_app) $(mine main) $(hidden)"
for i in 1 2 3; do app_; reset; s "input tap 312 2080" & when "$E/.new-main" "sleep 0.2; $STOP"; wait; sleep 8; [ "$(has_app)" = new ] || break; done
check "reset: Cancel in the middle changes nothing" "Resetting environment: Cancelled. The environment was not changed old $m " "$(said) $(has_app) $(mine main) $(hidden)"
for t in 0.1 0.6 1.2 2; do app_; reset; s "input tap 312 2080" & when "$E/.new-main" "sleep $t; $KILL"; wait; h="$(hidden | tr '\n' ' ')"; open; sleep 3
  check "reset: killed $t s after it began (left: $h), personal files and Windows are complete" "$m True " "$(mine main) $(s "[ -s $E/main/prefix/system.reg ] && [ -s $C/windows/system32/kernel32.dll ] && echo True") $(hidden)"; done
app_; reset; t="$(s 'date +%s')"; tap 312 2080 1; until_ 60 "s['activity'][0]['time']>=$t and 'kept personal files' in s['activity'][0]['text']"
check "reset: keeps personal files and removes programs" "Reset an environment and kept personal files new $m " "$(said) $(has_app) $(mine main) $(hidden)"
check "reset: a Windows program runs afterwards" "WINEPREFIX=$E/main/prefix" "$(launch main)"
d="$(s "ls $F/shared" | sha256sum)"; stop; reset; tap 724 316; tap 920 1870; shot erase-on; tap 312 2080 1; until_ 60 "'erased drive C:' in s['activity'][0]['text']"
check "reset: erases drive C: after the second yes, never drive D: or another environment" "Reset an environment and erased drive C: 0 True $m" \
  "$(said) $(s "ls -d $C/Folder* $C/users/xuser/Documents/Work 2>/dev/null" | wc -l) $([ "$d" = "$(s "ls $F/shared" | sha256sum)" ] && echo True) $(mine restored)"
# A shortcut on the home screen, with WinOS closed and with WinOS open.
for how in closed open; do stop; [ $how = closed ] || open
  s "am start -W -n com.winosapp/.MainActivity -a android.intent.action.VIEW --es app $(state "[a['id'] for a in s['apps'] if a['env_id']=='main' and a['path'].endswith('test64.exe')][0]") >/dev/null"; sleep 25; shot "shortcut-$how"
  check "shortcut with WinOS $how: the program opens and stays open" "1 True" "$(running test64.exe) $([ -n "$(s 'pidof com.winosapp')" ] && echo True)"; done
check "no system call was refused" "0" "$(sudo dmesg | grep -c 'type=1326')"
[ "$failed" = 0 ] || s 'logcat -d -t 80 "*:W"' | cut -c1-200
sudo docker rm -f droid >/dev/null; rm -rf "$tmp"; exit "$failed"
