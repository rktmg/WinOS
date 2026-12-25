#!/usr/bin/env bash
# Creates link-time stand-ins for Android system libraries, so WinOS links without the NDK.
# They carry only a SONAME; the real libraries come from the phone at load time.
# scripts/check-symbols.py then proves that every import exists in bionic at minSdk.
set -euo pipefail
out="${1:?output dir}"; here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$out"
for l in c m dl log android aaudio; do
  echo "" | clang --target=aarch64-linux-android26 -x c - -shared -nostdlib -fuse-ld=lld \
    -Wl,-soname,lib$l.so -o "$out/lib$l.so"
done
clang --target=aarch64-linux-android26 -O2 -fPIC -ffreestanding -c "$here/unwind_min.c" -o "$out/unwind_min.o"
rm -f "$out/libunwind.a"; llvm-ar rcs "$out/libunwind.a" "$out/unwind_min.o"
