#!/usr/bin/env bash
# Builds libwinosvk.so, the Vulkan bridge server (third_party/vortek, LGPL-2.1).
# Usage: build-vkbridge.sh host|android OUTPUT.so
# android needs BIONIC (a checkout of platform/bionic/libc) and uses no NDK.
set -euo pipefail
kind="${1:?host or android}"; out="$(realpath -m "${2:?output file}")"
root="$(cd "$(dirname "$0")/.." && pwd)"; v="$root/third_party/vortek"
flags=(-std=gnu11 -O2 -fPIC -fvisibility=hidden -shared -pthread -I"$v/vulkan-headers" -I"$v/server/include" -I"$v/common" -DVT_SERVER -DVK_USE_PLATFORM_ANDROID_KHR
       -w)
if [ "$kind" = host ]; then
    clang "${flags[@]}" -D_GNU_SOURCE "$v"/server/src/*.c "$v"/common/*.c -ldl -lm -o "$out"
else
    bionic="${BIONIC:?set BIONIC to the libc directory of a platform/bionic checkout}"
    sys="$(mktemp -d)"; trap 'rm -rf "$sys"' EXIT
    "$root/toolchain/make-sysroot.sh" "$sys"
    clang --target=aarch64-linux-android26 -nostdinc -isystem "$(clang -print-resource-dir)/include" \
        -isystem "$bionic/include" -isystem "$bionic/kernel/uapi" -isystem "$bionic/kernel/uapi/asm-arm64" -isystem "$bionic/kernel/android/uapi" \
        -I"$v/android-compat" "${flags[@]}" -nostdlib -fuse-ld=lld -Wl,-soname,libwinosvk.so -Wl,-z,max-page-size=16384 \
        "$v"/server/src/*.c "$v"/common/*.c -L"$sys" -lc -lm -ldl -llog -landroid -o "$out"
    llvm-strip --strip-unneeded "$out"
    undefined="$(llvm-nm -D -u "$out" | awk '$1 == "U" { print $2 }')"
    if echo "$undefined" | grep -q '^__[a-z]*[sdt]f[0-9a-z]*$'; then echo "needs compiler runtime: $undefined" >&2; exit 1; fi
fi
