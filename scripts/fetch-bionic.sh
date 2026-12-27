#!/usr/bin/env bash
# Gets the Android C library headers that build-vkbridge.sh needs (no NDK). Usage: fetch-bionic.sh FOLDER
set -euo pipefail
dir="${1:?folder}"
[ ! -f "$dir/libc/include/stdio.h" ] || exit 0
git clone -q --depth 1 --filter=blob:none --sparse --branch android-15.0.0_r1 https://github.com/aosp-mirror/platform_bionic "$dir"
git -C "$dir" sparse-checkout set libc/include libc/kernel/uapi libc/kernel/android
