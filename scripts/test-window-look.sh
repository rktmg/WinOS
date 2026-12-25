#!/usr/bin/env bash
# Tests "Modern Window Appearance" with real Windows programs: title buttons, resizing, and the registry before and after.
# usage: test-window-look.sh ASSETS.apk FOLDER_WITH_TEST_PROGRAMS [more.exe ...]
# Needs an ARM64 computer or QEMU with binfmt, and installed Windows support (winos-dev setup).
set -uo pipefail
apk="$(realpath "$1")"; w="$(realpath "$2")"; shift 2; more=(); for f in "$@"; do more+=("$(realpath "$f")"); done
cd "$(dirname "$0")/.."; dev="${WINOS_DEV:-target/release/winos-dev}"; out="${SHOT_DIR:-$(mktemp -d)}"
export WINOS_ASSETS="$apk"; env=/data/data/com.winosapp/files/envs/main; reg=$env/prefix/user.reg; failed=0; log="$out/log"
ok() { if [ "$2" = "$3" ]; then echo "ok   $1"; else failed=1; echo "FAIL $1: wanted '$2', got '$3'"; tail -15 "$log"
  [ -z "${GITHUB_ACTIONS:-}" ] || echo "::error title=Window look::$1: wanted '$2', got '$3'"; fi; }
run() { WINOS_MODERN=$1 timeout 300 "$dev" "${@:2}" > "$log" 2>&1; }
rects() { grep -o 'Rect {[^}]*}' "$log" | sed 's/[^0-9 -]//g' | tr -s ' ' | sed 's/^ //;s/ $//' | tr '\n' '|'; }
# Every value of the registry as one line, without Wine's time stamps.
dump() { python3 -I - "$1" <<'P'
import sys
key = ""
for l in open(sys.argv[1], encoding="utf-8", errors="surrogateescape").read().replace("\\\n", "").split("\n"):
    if l.startswith("["): key = l[:l.rindex("]") + 1]
    elif l and not l.startswith(("#", ";", "WINE")): sys.stdout.buffer.write((key + " " + l + "\n").encode("utf-8", "surrogateescape"))
P
}
value() { dump $reg | awk -v p="$1" 'index($0, p) == 1' | sed 's/.*=//' | tr -d '"'; }
six() { local n; for n in ActiveTitle InactiveTitle GradientActiveTitle GradientInactiveTitle InactiveTitleText; do printf '%s|' "$(value "[Control Panel\\\\\\\\Colors] \"$n\"")"; done
  value '[Control Panel\\\\Desktop\\\\WindowMetrics] "CaptionWidth"'; }
old='50 150 250|128 128 128|50 150 250|128 128 128|200 200 200|18'; new='245 245 245|245 245 245|245 245 245|245 245 245|110 110 110|25'

run 0 tool 'reg add HKCU\Software\WinOSTest /v Volume /d 42 /f'
mkdir -p $env/prefix/drive_c/users/xuser/Documents; echo keep > $env/prefix/drive_c/users/xuser/Documents/mine.txt
run 0 tool notepad wait:1500; ok "off: registry has Wine's values and no record" "$old no" "$(six) $([ -e $env/window-look.json ] && echo yes || echo no)"
dump $reg | sort > "$out/before"

for m in 0 1; do
  name=$([ $m = 1 ] && echo on || echo off)
  for n in 64 32; do
    run $m run "$w/caption$n.exe" wait:4500 windows
    r="$(grep -o 'client [0-9x]*\|total -\?[0-9]*' "$log" | tr '\n' ' ')"
    if [ $m = 1 ]; then ok "on: $n-bit, every drawn button pixel reacts correctly, same client size" "client 692x266 total 0 " "$r"
    else ok "off: $n-bit, unchanged from 0.3.0 (12 pixels react wrongly)" "client 692x266 total 12 " "$r"; fi
  done
  run $m tool notepad wait:2500 windows "shot:$out/notepad-$name.png" button:max wait:1500 windows "shot:$out/notepad-max-$name.png" button:max wait:1500 windows corner:150,-90 wait:1200 windows button:min wait:1800 windows button:min wait:1800 windows button:close wait:4000 windows
  # Notepad remembers its size, so everything is compared with the size at the start.
  read -r x y a b <<<"$(rects | cut -d'|' -f1)"
  # A quick drag can lose its last movement, with or without the setting; every one of the ten movements is 15 by 9.
  got="$(rects | sed "s/$x $y $((a+135)) $((b-81))|/$x $y $((a+150)) $((b-90))|/g")"
  ok "$name: Notepad maximize, restore, resize, minimize, restore, close" "$x $y $a $b|-4 -4 1288 728|$x $y $a $b|$x $y $((a+150)) $((b-90))|0 689 160 31|$x $y $((a+150)) $((b-90))|" "$got"
  for n in 64 32; do
    run $m run "$w/test$n.exe" wait:3000 type:ok wait:1000 click:140,180 wait:2500 windows audio "shot:$out/test$n-$name.png" button:max wait:1500 windows button:max wait:1500 windows button:close wait:4000 windows
    ok "$name: $n-bit program types, clicks, plays sound, maximizes, restores, closes" "click 1 yes 3" "$(grep -o 'click 1' "$log" | head -1) $(grep -q 'audio streams=[1-9]' "$log" && echo yes) $(rects | tr -cd '|' | wc -c)"
  done
  for f in "${more[@]}"; do
    b="$(basename "$f" .exe)"
    # A program may remember its window, so both runs start with the same user files.
    u=$env/prefix/drive_c/users; [ -e "$out/users" ] || cp -a "$u" "$out/users"; rm -rf "$u"; cp -a "$out/users" "$u"
    run $m run "$f" wait:25000 windows audio "shot:$out/$b-$name.png" corner:-120,-80 wait:3000 windows button:max wait:3000 windows button:max wait:3000 windows button:min wait:3000 windows button:max wait:4000 windows audio "shot:$out/$b-end-$name.png" button:close wait:8000 windows
    echo "     $b $name: $(rects)  $(grep audio "$log" | tr -s ' ' | tr '\n' ' ')$(grep '^ended' "$log")"
    rects | sed "s/|0 0 1172 648/|0 0 1160 640/g" > "$out/$b-$name.rects"; grep -o 'streams=[0-9]*' "$log" | head -1 > "$out/$b-$name.audio"
  done
done
for f in "${more[@]}"; do b="$(basename "$f" .exe)"
  ok "$b: same window sizes and sound streams on and off" "$(cat "$out/$b-off.rects") $(cat "$out/$b-off.audio")" "$(cat "$out/$b-on.rects") $(cat "$out/$b-on.audio")"
done
ok "on: exactly the six values changed" "$new" "$(six)"
run 1 tool notepad wait:1500; ok "on: Wine keeps the values after more starts" "$new" "$(six)"
dump $reg | sort > "$out/on"
ok "on: a program's own setting and a document are kept" "42 keep" "$(value '[Software\\\\WinOSTest] "Volume"') $(cat $env/prefix/drive_c/users/xuser/Documents/mine.txt)"
run 0 tool notepad wait:1500; dump $reg | sort > "$out/after"
ok "off again: Wine's values are back, the record is gone" "$old no" "$(six) $([ -e $env/window-look.json ] && echo yes || echo no)"
d="$(diff "$out/before" "$out/after" | grep '^[<>]' | grep -avE 'WindowMetrics|Colors' | head -8)"; echo "     other registry changes by the programs: ${d:-none}"
ok "off again: colours and sizes are identical to the start" "" "$(diff <(grep -aE 'WindowMetrics|\\Colors|ThemeManager' "$out/before") <(grep -aE 'WindowMetrics|\\Colors|ThemeManager' "$out/after"))"
exit $failed
