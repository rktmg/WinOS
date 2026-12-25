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
boot 16.0.0_64only-latest || boot 15.0.0_64only-latest || boot 14.0.0_64only-latest || boot 13.0.0_64only-latest || boot 12.0.0_64only-latest || exit 1
set -x
s 'getprop ro.build.version.release; getprop ro.product.cpu.abilist; getenforce; id'
sudo docker logs droid | tail -5; sudo dmesg | tail -5
sudo docker cp w.apk droid:/data/local/tmp/w.apk; s 'pm install -r /data/local/tmp/w.apk'
s 'logcat -c; am start -W -n com.winosapp/.MainActivity'; sleep 6
shot() { s 'screencap -p /data/local/tmp/s.png'; sudo docker cp droid:/data/local/tmp/s.png . ; sudo chmod 644 s.png; python3 -c 'import PIL' 2>/dev/null || pip install -q pillow --break-system-packages; python3 -c "
from PIL import Image;im=Image.open('s.png').convert('RGB');print(im.size);im.thumbnail((620,620));im.save('s.jpg',quality=60)"; set +x; echo "SHOT $1 $(base64 -w0 s.jpg)"; set -x; }
shot first; s 'logcat -d | tail -150'; s 'ps -A | grep -E "winos|app"'; s 'P=$(pidof com.winosapp); grep -E "Seccomp|NoNewPrivs|Sig" /proc/$P/status'
