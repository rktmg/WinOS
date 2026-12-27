#!/usr/bin/env bash
# Builds resources/runtime/mesa-<version>.tzst: an ARM64 glibc libGL with llvmpipe, softpipe and Zink.
# usage: build-mesa.sh MESA_SOURCE_DIR
# The source is Ubuntu 24.04's "mesa=25.2.8-0ubuntu0.24.04.5" (apt-get source). Needs meson, ninja, python3-mako, pyyaml, ply,
# aarch64-linux-gnu-gcc, and the ARM64 development files of libx11, libxext, libxfixes, libxcb*, libxshmfence, libxxf86vm,
# libxrandr, libdrm, zlib, libzstd, libtinfo, LLVM 18 and Polly. On an x86 computer also QEMU user mode, for llvm-config.
# Set LLVM_CONFIG and PKG_CONFIG when the ARM64 files are not in the system paths.
set -euo pipefail
src="$(realpath "${1:?Mesa source folder}")"; root="$(cd "$(dirname "$0")/.." && pwd)"; v=25.2.8
[ "$(cat "$src/VERSION")" = "$v" ] || { echo "Expected Mesa $v"; exit 1; }
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
cp -a "$src" "$tmp/src"
patch -d "$tmp/src" -p1 < "$root/third_party/mesa/winos-xlib-glx.patch"
cat > "$tmp/cross.ini" <<INI
[binaries]
c = 'aarch64-linux-gnu-gcc'
cpp = 'aarch64-linux-gnu-g++'
ar = 'aarch64-linux-gnu-ar'
strip = 'aarch64-linux-gnu-strip'
pkg-config = '${PKG_CONFIG:-aarch64-linux-gnu-pkg-config}'
llvm-config = '${LLVM_CONFIG:-/usr/lib/llvm-18/bin/llvm-config}'
[host_machine]
system = 'linux'
cpu_family = 'aarch64'
cpu = 'aarch64'
endian = 'little'
INI
meson setup "$tmp/build" "$tmp/src" --cross-file "$tmp/cross.ini" --buildtype=release \
  -Dglx=xlib -Dplatforms=x11 -Dgallium-drivers=llvmpipe,softpipe,zink -Dvulkan-drivers= -Degl=disabled -Dgbm=disabled \
  -Dgles1=disabled -Dgles2=disabled -Dopengl=true -Dglvnd=disabled -Dllvm=enabled -Dshared-llvm=disabled -Dvalgrind=disabled \
  -Dlibunwind=disabled -Dlmsensors=disabled -Dzstd=enabled -Dxmlconfig=disabled -Dexpat=disabled -Dvideo-codecs= \
  -Dgallium-va=disabled -Dgallium-vdpau=disabled -Dbuild-tests=false
ninja -C "$tmp/build"
# The runtime has no libtinfo.so.6, so LLVM's terminal library is linked in statically.
tinfo="$(aarch64-linux-gnu-gcc -print-file-name=libtinfo.a)"
(cd "$tmp/build" && bash -c "$(ninja -t commands src/gallium/targets/libgl-xlib/libGL.so.1.5.0 | tail -1 | sed "s| -ltinfo | $tinfo |g")")
mkdir -p "$tmp/pkg/usr/lib"
aarch64-linux-gnu-strip -o "$tmp/pkg/usr/lib/libGL.so.1.7.0" "$tmp/build/src/gallium/targets/libgl-xlib/libGL.so.1.5.0"
# Marks this build, so that an existing installation knows to replace its older libGL.
echo 2 > "$tmp/pkg/usr/lib/winos-mesa-r2"
tar -C "$tmp/pkg" --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner --mode=u+rwX,go+rX,go-w -cf - usr | zstd -19 -T0 -qf -o "$root/resources/runtime/mesa-$v.tzst"
(cd "$root/resources/runtime" && sha256sum *.tzst *.json *.box64rc > SHA256SUMS)
