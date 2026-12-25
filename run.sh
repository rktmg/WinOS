set -x
uname -a; getconf PAGESIZE; grep -E 'BINDER|VA_BITS=|ASHMEM' /boot/config-$(uname -r)
sudo modprobe binder_linux devices=binder,hwbinder,vndbinder || { sudo apt-get update -q >/dev/null; sudo apt-get install -qy linux-modules-extra-$(uname -r) | tail -2; sudo modprobe binder_linux devices=binder,hwbinder,vndbinder; }
ls -l /dev/binder* ; lsmod | grep binder
curl -sSfL -o w.apk https://github.com/rktmg/WinOS/raw/main/release/WinOS-0.1.0-arm64.apk; sha256sum w.apk
for m in ip_tables iptable_filter iptable_nat iptable_mangle iptable_raw ip6_tables ip6table_filter ip6table_nat ip6table_mangle ip6table_raw xt_bpf xt_owner xt_mark xt_MARK xt_connmark xt_CONNMARK xt_quota2 xt_quota xt_limit xt_conntrack xt_state xt_nat xt_MASQUERADE xt_TCPMSS xt_NFLOG xt_socket xt_CT xt_comment xt_multiport xt_helper xt_policy xt_connlimit xt_tcpudp xt_IDLETIMER xt_DSCP sch_ingress sch_clsact cls_bpf act_bpf cls_u32 cls_matchall tun; do sudo modprobe $m 2>/dev/null || echo -n "no:$m "; done; echo
s() { sudo docker exec droid sh -c "$1"; }
boot() {
  docker pull -q redroid/redroid:$1 || return 1
  sudo docker rm -f droid 2>/dev/null
  sudo docker run -itd --privileged --name droid redroid/redroid:$1 androidboot.redroid_width=1080 androidboot.redroid_height=2340 androidboot.redroid_dpi=440 androidboot.redroid_gpu_mode=guest androidboot.use_memfd=1
  local i; for i in $(seq 40); do [ "$(s 'getprop sys.boot_completed')" = 1 ] && { echo "BOOTED $1 after $i"; return 0; }; sleep 3; done
  echo "NO BOOT $1"; s 'logcat -d -b all | grep -E " F |FATAL|abort|iptables.*(rror|fail)|received signal|netd" | grep -v "signal 9" | head -30'; return 1
}
set +x
boot 15.0.0_64only-latest || boot 14.0.0_64only-latest || boot 13.0.0_64only-latest || boot 12.0.0_64only-latest || exit 1
set -x
s 'getprop ro.build.version.release; getprop ro.product.cpu.abilist; getenforce; id'
sudo docker logs droid | tail -5; sudo dmesg | tail -5
sudo docker cp w.apk droid:/data/local/tmp/w.apk; s 'pm install -r /data/local/tmp/w.apk'
s 'logcat -c; am start -W -n com.winosapp/.MainActivity'; sleep 6
shot() { s 'screencap -p /data/local/tmp/s.png'; sudo docker cp droid:/data/local/tmp/s.png . ; sudo chmod 644 s.png; python3 -c 'import PIL' 2>/dev/null || pip install -q pillow --break-system-packages; python3 -c "
from PIL import Image;im=Image.open('s.png').convert('RGB');print(im.size);im.thumbnail((620,620));im.save('s.jpg',quality=60)"; set +x; echo "SHOT $1 $(base64 -w0 s.jpg)"; }
set +x
tap() { s "input tap $1 $2"; sleep ${3:-1.5}; }
ps_() { s 'ps -A -o USER,PID,PPID,S,NAME,ARGS | grep -E "u0_a87|USER" | grep -v " ps "' | cut -c1-200; }
F=/data/data/com.winosapp/files
mark() { s 'logcat -c'; }
logs() { echo "--- logcat"; s 'logcat -d -b all' | grep -iE 'winos|box64|wine|SIGSYS|seccomp|avc|tombston|DEBUG  |libc    |lowmemory|phantom|ForegroundService|FATAL|AndroidRuntime' | grep -v SELinux | tail -${1:-60} | cut -c1-260; }
ui() { s 'uiautomator dump /data/local/tmp/u.xml >/dev/null; cat /data/local/tmp/u.xml' | grep -oE 'text="[^"]+"[^>]*bounds="[^"]+"' | sed -E 's/ resource-id.*bounds=/ /' ; }
click() { local b; b=$(ui | grep -F "text=\"$1\"" | tail -1 | grep -oE '\[[0-9]+,[0-9]+\]' | tr -d '[]' | tr ',\n' '  '); echo "click $1 at $b"; set -- $b; [ -n "$4" ] && tap $((($1+$3)/2)) $((($2+$4)/2)) 3; }
echo "### SETUP"; tap 316 808 0
for i in $(seq 60); do s "test -f $F/rootfs/.winos-version && test -f $F/envs/main/prefix/system.reg" && break; sleep 1; done; echo "setup finished after ~$i s"; sleep 4; shot setup
s "ls -la $F $F/rootfs/usr/local/bin; cat $F/winos.json | head -c 1500"
for f in test64.exe test32.exe; do sudo docker cp $f droid:/data/local/tmp/$f; s "mkdir -p /sdcard/Download; cp /data/local/tmp/$f /sdcard/Download/$f"; done; s "cp $F/rootfs/opt/wine/lib/wine/x86_64-windows/notepad.exe /sdcard/Download/notepad.exe; chmod 666 /sdcard/Download/*.exe; ls -l /sdcard/Download"
report() { shot $1; echo "--- ps"; ps_; echo "--- box64 status"; s 'for p in $(pgrep -f box64); do echo "$p $(tr "\0" " " </proc/$p/cmdline | cut -c1-120)"; grep -E "State|SigBlk|SigIgn|Seccomp:" /proc/$p/status | tr "\n" " "; echo; done'; echo "--- last-run.log"; s "tail -c 3000 $F/logs/last-run.log; tail -c 800 $F/logs/crash.log"; echo "--- activity"; s "grep -A60 activity $F/winos.json"; logs; }
sed 's/.*/#ifdef __NR_&\n__NR_&,\n#endif/' seccomp/allowed.txt > seccomp/allowed.h; gcc -static -nostdlib -ffreestanding -fno-stack-protector -mno-outline-atomics -O1 -DDENY=SECCOMP_RET_KILL_PROCESS -o box64w seccomp/box64.c || exit 1
tap 540 1500 1; report() { shot $1; ps_ | wc -l; echo "--- last-run.log"; s "tail -c 3000 $F/logs/last-run.log"; echo "--- activity"; s "grep -A12 activity $F/winos.json"; }
audit() { echo "--- denied system calls"; sudo dmesg | grep 'type=1326' | grep -oE 'comm="[^"]*"|syscall=[0-9]+|sig=[0-9]+' | paste - - - | sort | uniq -c | sort -rn | head -40; }
sudo docker cp box64w droid:/data/local/tmp/box64w; s "cd $F/rootfs/usr/local/bin; mv box64 box64.real; cp /data/local/tmp/box64w box64; chown u0_a87:u0_a87 box64; chmod 700 box64; ls -l"
sudo sysctl -w kernel.printk_ratelimit=0; cat /proc/sys/kernel/seccomp/actions_logged
notepad() { tap 970 2120 2; tap 321 1008 3; s 'input swipe 540 1700 540 700 600'; sleep 2; tap 748 1069 2; sleep 12; }
s 'settings put secure immersive_mode_confirmations confirmed'
stopall() { s 'am force-stop com.winosapp; pkill -9 -f wineserver; pkill -9 -f "[.]exe"; pkill -9 -f box64'; sleep 1; s 'am start -W -n com.winosapp/.MainActivity >/dev/null'; sleep 4; }
stopall
echo "### SELINUX"; C=/system/etc/selinux/plat_sepolicy.cil; s "grep -E 'allow untrusted_app_27(_[0-9]+)? .*(app_data_file|tmpfs|ashmem|appdomain_tmpfs|self)' $C | head -40; grep -E 'untrusted_app_27' $C | grep -E 'execute_no_trans|typeattributeset' | head; grep -n untrusted_app /system/etc/selinux/plat_seapp_contexts"
echo "### PROMPT"; s 'pm revoke com.winosapp android.permission.POST_NOTIFICATIONS; pm clear-permission-flags com.winosapp android.permission.POST_NOTIFICATIONS user-set user-fixed review-required; dumpsys package com.winosapp | grep -A1 POST_NOT'
stopall; notepad; shot prompt; ps_ | wc -l; s 'dumpsys activity activities | grep -E "ResumedActivity|topResumed"'
stopall; echo "### HOME WHILE STARTING"; tap 970 2120 2; tap 321 1008 3; s 'input swipe 540 1700 540 700 600'; sleep 2; tap 748 1069 1; s 'input keyevent 3'; sleep 6; ps_; s 'am start -n com.winosapp/.MainActivity >/dev/null'; sleep 12; shot resumed; ps_ | wc -l
stopall; echo "### LOCK WHILE RUNNING"; notepad; s 'input keyevent 223'; sleep 5; s 'input keyevent 224; wm dismiss-keyguard'; sleep 4; s 'input text back'; sleep 3; shot unlocked
