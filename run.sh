set -x
uname -a; getconf PAGESIZE; grep -E 'BINDER|VA_BITS=|ASHMEM' /boot/config-$(uname -r)
sudo modprobe binder_linux devices=binder,hwbinder,vndbinder || { sudo apt-get update -q >/dev/null; sudo apt-get install -qy linux-modules-extra-$(uname -r) | tail -2; sudo modprobe binder_linux devices=binder,hwbinder,vndbinder; }
ls -l /dev/binder* ; lsmod | grep binder
curl -sSfL -o w.apk https://github.com/rktmg/WinOS/raw/main/release/WinOS-0.1.0-arm64.apk; sha256sum w.apk
for t in 16.0.0_64only-latest 15.0.0_64only-latest 14.0.0_64only-latest; do docker pull -q redroid/redroid:$t && break; done
sudo docker run -itd --privileged --name droid redroid/redroid:$t androidboot.redroid_width=1080 androidboot.redroid_height=2340 androidboot.redroid_dpi=440 androidboot.redroid_gpu_mode=guest androidboot.use_memfd=1
s() { sudo docker exec droid sh -c "$1"; }
set +x; for i in $(seq 40); do [ "$(s 'getprop sys.boot_completed')" = 1 ] && break; sleep 3; done; set -x; echo "boot loop $i"
s 'getprop ro.build.version.release; getprop ro.product.cpu.abilist; getenforce; id'
sudo docker logs droid | tail -5; sudo dmesg | tail -5
sudo docker cp w.apk droid:/data/local/tmp/w.apk; s 'pm install -r /data/local/tmp/w.apk'
s 'logcat -c; am start -W -n com.winosapp/.MainActivity'; sleep 6
shot() { s 'screencap -p /data/local/tmp/s.png'; sudo docker cp droid:/data/local/tmp/s.png . ; sudo chmod 644 s.png; python3 -c 'import PIL' 2>/dev/null || pip install -q pillow --break-system-packages; python3 -c "
from PIL import Image;im=Image.open('s.png').convert('RGB');print(im.size);im.thumbnail((620,620));im.save('s.jpg',quality=60)"; set +x; echo "SHOT $1 $(base64 -w0 s.jpg)"; set -x; }
shot first; s 'logcat -d | tail -150'; s 'ps -A | grep -E "winos|app"'; s 'P=$(pidof com.winosapp); grep -E "Seccomp|NoNewPrivs|Sig" /proc/$P/status'
