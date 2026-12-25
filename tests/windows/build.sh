#!/usr/bin/env bash
# Builds the Windows test programs and installers into /tmp/wtest.
set -euo pipefail; cd "$(dirname "$0")"; mkdir -p /tmp/wtest
for a in x86_64:64 i686:32; do t=${a%:*}-w64-mingw32; n=${a#*:}
  $t-windres test.rc -O coff -o /tmp/wtest/r$n.o; $t-gcc -O2 -mwindows winostest.c /tmp/wtest/r$n.o -o /tmp/wtest/test$n.exe -lwinmm; done
x86_64-w64-mingw32-g++ -O2 -mwindows d3dtest.cpp -o /tmp/wtest/d3dtest.exe -ld3d9 -ld3d11 -ldxgi -static
x86_64-w64-mingw32-gcc -O2 -mwindows padtest.c -o /tmp/wtest/padtest.exe -lxinput
makensis -V2 setup.nsi; wixl -o /tmp/wtest/sample.msi sample.wxs; ls -la /tmp/wtest
