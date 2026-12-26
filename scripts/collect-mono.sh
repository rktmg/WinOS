#!/usr/bin/env bash
# Builds resources/runtime/mono-<version>.tzst from the official Wine Mono release that Wine 10.10 asks for.
# usage: collect-mono.sh [wine-mono-10.1.0-x86.tar.xz]   (downloads it when no file is given)
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"; v=10.1.0
sha=7f4763edd350503a3a70b1bbbdbff944f1f4bb1552f0731957363d162ce2589a
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
file="${1:-$tmp/mono.tar.xz}"
[ -n "${1:-}" ] || curl -sSfL -o "$file" "https://github.com/wine-mono/wine-mono/releases/download/wine-mono-$v/wine-mono-$v-x86.tar.xz"
echo "$sha  $file" | sha256sum -c --quiet
dir="$tmp/x/opt/wine/share/wine/mono"; mkdir -p "$dir"
tar -C "$dir" -xf "$file"
# Build tools and reference assemblies: programs do not use them when they run.
(cd "$dir/wine-mono-$v/lib/mono" && rm -rf -- *-api msbuild xbuild xbuild-frameworks lldb)
tar -C "$tmp/x" --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner --mode=u+rwX,go+rX,go-w -cf - opt | zstd -19 -T0 -qf -o "$root/resources/runtime/mono-$v.tzst"
(cd "$root/resources/runtime" && sha256sum *.tzst *.json *.box64rc > SHA256SUMS)
