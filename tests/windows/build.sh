#!/usr/bin/env bash
# Builds the Windows test programs and installers into /tmp/wtest.
set -euo pipefail; cd "$(dirname "$0")"; mkdir -p /tmp/wtest
for a in x86_64:64 i686:32; do t=${a%:*}-w64-mingw32; n=${a#*:}
  $t-windres test.rc -O coff -o /tmp/wtest/r$n.o; $t-gcc -O2 -mwindows winostest.c /tmp/wtest/r$n.o -o /tmp/wtest/test$n.exe -lwinmm; done
x86_64-w64-mingw32-g++ -O2 -mwindows d3dtest.cpp -o /tmp/wtest/d3dtest.exe -ld3d9 -ld3d11 -ldxgi -static
cp /tmp/wtest/d3dtest.exe /tmp/wtest/d3dtest64.exe
i686-w64-mingw32-g++ -O2 -mwindows d3dtest.cpp -o /tmp/wtest/d3dtest32.exe -ld3d9 -ld3d11 -ldxgi -static
x86_64-w64-mingw32-gcc -O2 -mwindows padtest.c -o /tmp/wtest/padtest.exe -lxinput
makensis -V2 setup.nsi; wixl -o /tmp/wtest/sample.msi sample.wxs; ls -la /tmp/wtest
# Programs that must fail, with a reason the user can read.
printf 'LIBRARY nothere.dll\nEXPORTS\nnothere\n' > "/tmp/wtest/nothere.def"
x86_64-w64-mingw32-dlltool -d "/tmp/wtest/nothere.def" -l "/tmp/wtest/libnothere.a" -D nothere.dll
x86_64-w64-mingw32-gcc -O1 -mwindows -o "/tmp/wtest/missingdll.exe" "missingdll.c" "/tmp/wtest/libnothere.a"
x86_64-w64-mingw32-gcc -O1 -mwindows -o "/tmp/wtest/crash.exe" "crash.c"
x86_64-w64-mingw32-gcc -O1 -mwindows -o "/tmp/wtest/audiocaps64.exe" audiocaps.c -lole32 -lksuser
i686-w64-mingw32-gcc -O1 -mwindows -o "/tmp/wtest/audiocaps32.exe" audiocaps.c -lole32 -lksuser
# Title buttons: where they are drawn and where they react.
x86_64-w64-mingw32-gcc -O1 -mwindows -o "/tmp/wtest/caption64.exe" captiontest.c
i686-w64-mingw32-gcc -O1 -mwindows -o "/tmp/wtest/caption32.exe" captiontest.c
# OpenGL through WGL, and .NET Framework programs (needs mcs).
x86_64-w64-mingw32-gcc -O1 -mwindows -o "/tmp/wtest/gltest64.exe" gltest.c -lopengl32 -lgdi32
i686-w64-mingw32-gcc -O1 -mwindows -o "/tmp/wtest/gltest32.exe" gltest.c -lopengl32 -lgdi32
for n in 64:x64 32:x86; do mcs -nologo -target:winexe -platform:${n#*:} -r:System.Windows.Forms.dll -out:/tmp/wtest/dotnet${n%:*}.exe dotnettest.cs; done
