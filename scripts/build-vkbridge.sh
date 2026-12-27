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
fi
