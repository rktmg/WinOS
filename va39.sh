# Boots a kernel with 39-bit addresses (like many phones) and runs the released runtime there.
sudo apt-get update -q >/dev/null; sudo apt-get install -qy qemu-system-arm busybox-static cpio >/dev/null
mkdir -p k && cd k; img=$(apt-cache depends linux-image-raspi | grep -oE 'linux-image-[0-9][^ ]*raspi' | head -1); echo "kernel $img"
apt-get download -q $img ${img/image/modules} >/dev/null; for d in *.deb; do dpkg-deb -x $d .; done; ls boot lib/modules 2>/dev/null; grep -E 'VA_BITS|PL011|ARM_GIC|SMP=|SYSVIPC|RD_' boot/config-*; cd ..
command -v rustup || { curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal >/dev/null; . ~/.cargo/env; }
cd winos; r=$(cat toolchain/rust-version.txt); rustup toolchain install $r --profile minimal >/dev/null 2>&1; cargo +$r build -q --release --locked -p winos-dev; cd ..
sudo install -d -o $USER /data/data/com.winosapp; export WINOS_ASSETS=$PWD/winos/release/WinOS-0.1.0-arm64.apk; D=winos/target/release/winos-dev; $D setup | tail -1
for b in 48; do $D tool notepad wait:3000 windows 2>&1 | tail -4; done
I=/tmp/i; mkdir -p $I/{bin,proc,sys,dev,tmp,data/data,t}; cp /usr/bin/busybox $I/bin/; cp $D $I/bin/; cp test64.exe test32.exe $I/t/
ldd $D | grep -oE '/[^ ]+' | while read l; do install -D $l $I$l; done; cp -a /data/data/com.winosapp $I/data/data/; cp $WINOS_ASSETS $I/t/w.apk
cat > $I/init <<'X'
#!/bin/busybox sh
/bin/busybox --install -s /bin; export PATH=/bin
mount -t proc p /proc; mount -t sysfs s /sys; mount -t devtmpfs d /dev; ip link set lo up
uname -a; free -m; echo "highest address: $(tail -2 /proc/self/maps | head -1)"
export WINOS_ASSETS=/t/w.apk
echo "=== notepad"; timeout 400 winos-dev tool notepad wait:20000 windows; tail -5 /data/data/com.winosapp/files/logs/last-run.log
echo "=== 64"; timeout 400 winos-dev run /t/test64.exe wait:10000 windows
echo "=== 32"; timeout 400 winos-dev run /t/test32.exe wait:10000 windows
echo "=== done"; poweroff -f
X
chmod +x $I/init; (cd $I; sudo find . | sudo cpio -o -H newc 2>/dev/null) > i.cpio; ls -lh i.cpio
K=$(ls k/boot/vmlinuz-*); sudo chmod 644 $K; file $K; if file $K | grep -q gzip; then zcat $K > Image; else cp $K Image; fi
timeout 1500 qemu-system-aarch64 -M virt -cpu cortex-a76 -smp 4 -m 8G -kernel Image -initrd i.cpio -append "console=ttyAMA0 panic=-1 loglevel=4" -nographic -no-reboot < /dev/null 2>&1 | tail -80
