#!/usr/bin/env bash
# Collects the third-party runtime from a Winlator checkout into resources/runtime.
# Left out on purpose: Microsoft fonts and DLLs (arial.ttf, mfc42.dll, wincomponents/*), 7-Zip,
# Winlator's own helper programs, wallpapers and branding.
set -euo pipefail
src="${1:?path to winlator checkout (with submodules)}"; out="$(cd "$(dirname "$0")/.." && pwd)/resources/runtime"
a="$src/app/app/src/main/assets"; tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
mkdir -p "$out"
cp "$a/rootfs.tzst" "$a/common_dlls.json" "$a/box64/box64-0.4.4.tzst" "$a/box64/default.box64rc" "$out/"
cp "$a/container_pattern.tzst" "$out/prefix.tzst"
cp "$a/dxwrapper/dxvk-2.4.1.tzst" "$a/dxwrapper/dxvk-1.10.3.tzst" "$a/dxwrapper/vkd3d-2.14.1.tzst" "$a/graphics_driver/turnip-26.2.0.tzst" "$out/"
mkdir "$tmp/x"
zstd -dc "$a/rootfs_patches.tzst" | tar xf - -C "$tmp/x" ./usr/lib/alsa-lib ./usr/share/icons
tar cf - -C "$tmp/x" --owner=0 --group=0 usr | zstd -19 -qf -o "$out/extras.tzst"
fonts=/usr/share/fonts/truetype/liberation
mkdir "$tmp/f"; cp "$fonts"/Liberation{Sans,Serif,Mono}-{Regular,Bold,Italic,BoldItalic}.ttf "$tmp/f/"
tar cf - -C "$tmp/f" --owner=0 --group=0 . | zstd -19 -qf -o "$out/fonts.tzst"
ls -la "$out"; du -sh "$out"
