#!/usr/bin/env bash
# Builds the guest half of the Vulkan bridge (ARM64 glibc) and packs resources/runtime/vkbridge-<version>.tzst.
# Needs aarch64-linux-gnu-gcc, the X11 headers (libx11-dev) and zstd.
set -euo pipefail
cd "$(dirname "$0")/.."
v=third_party/vortek; g="$v/guest"; version=1
w="$(mktemp -d)"; trap 'rm -rf "$w"' EXIT
# Only the X11 headers come from the host: they are the same for every processor.
mkdir -p "$w/x11/X11" && cp -r /usr/include/X11/. "$w/x11/X11/"
mkdir -p "$w/root/usr/lib" "$w/root/usr/share/vulkan/icd.d"
aarch64-linux-gnu-gcc -std=gnu11 -O2 -fPIC -shared -w -D_GNU_SOURCE -DVK_USE_PLATFORM_XLIB_KHR \
    -I"$v/vulkan-headers" -I"$g/include" -idirafter "$v/server/include" -idirafter "$w/x11" \
    -ffile-prefix-map="$PWD=." -Wl,-Bsymbolic -Wl,--version-script="$g/export_symbols" -Wl,--no-undefined -Wl,--build-id=none \
    "$g"/src/*.c -lpthread -lm -s -o "$w/root/usr/lib/libvulkan_winos_bridge.so"
cat > "$w/root/usr/share/vulkan/icd.d/winos_bridge_icd.aarch64.json" <<'J'
{
    "file_format_version": "1.0.1",
    "ICD": { "library_path": "../../../lib/libvulkan_winos_bridge.so", "library_arch": "64", "api_version": "1.3.302" }
}
J
tar -C "$w/root" --sort=name --mtime='2026-01-01 00:00Z' --owner=0 --group=0 --numeric-owner -cf - usr | zstd -19 -q -f -o "resources/runtime/vkbridge-$version.tzst"
(cd resources/runtime && sed -i "/ vkbridge-/d" SHA256SUMS && sha256sum "vkbridge-$version.tzst" >> SHA256SUMS)
ls -l "resources/runtime/vkbridge-$version.tzst"
