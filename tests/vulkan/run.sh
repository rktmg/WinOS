#!/usr/bin/env bash
# Builds both halves of the Vulkan bridge for this computer and runs them against its Vulkan driver.
# Needs clang, libvulkan-dev, libx11-dev and a Vulkan driver (mesa-vulkan-drivers gives the software one).
set -euo pipefail
cd "$(dirname "$0")/../.."
out="$(mktemp -d)"; trap 'rm -rf "$out"' EXIT
g=third_party/vortek/guest
scripts/build-vkbridge.sh host "$out/server.so"
clang -std=gnu11 -O2 -fPIC -shared -w -D_GNU_SOURCE -DVK_USE_PLATFORM_XLIB_KHR -Ithird_party/vortek/vulkan-headers -I$g/include -idirafter third_party/vortek/server/include \
    -Wl,-Bsymbolic -Wl,--version-script=$g/export_symbols -Wl,--no-undefined $g/src/*.c -lpthread -lm -o "$out/guest.so"
clang -std=gnu11 -O1 -g -Wall -Wno-unused-parameter -D_GNU_SOURCE -Ithird_party/vortek/vulkan-headers -Ithird_party/vortek/server/include tests/vulkan/bridge_test.c -ldl -o "$out/bridge_test"
timeout 120 "$out/bridge_test" "$out/server.so" "$out/guest.so"
