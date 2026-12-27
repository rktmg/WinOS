#!/usr/bin/env bash
# Runs real Windows programs with the runtime from an APK and checks what they do.
# usage: test-runtime.sh WinOS.apk [folder with the programs from tests/windows/build.sh]
# Needs an ARM64 computer, or QEMU user mode with binfmt. Writes to /data/data/com.winosapp.
set -uo pipefail
apk="$(realpath "${1:?APK}")"; w="${2:-/tmp/wtest}"; cd "$(dirname "$0")/.."
dev="${WINOS_DEV:-target/release/winos-dev}"; [ -x "$dev" ] || cargo build --release --locked -q -p winos-dev || exit 1
export WINOS_ASSETS="$apk"; data=/data/data/com.winosapp/files
[ ! -e "$data/rootfs" ] || [ "${WINOS_FRESH:-}" = 1 ] || { echo "$data is in use. Set WINOS_FRESH=1 to delete it."; exit 1; }
rm -rf "${data:?}"; mkdir -p "$data"; failed=0; tmp="$(mktemp -d)"; log="$tmp/log"
cp resources/runtime/box64-0.4.4.tzst "$tmp/box64-0.4.4-copy.tzst"
check() { # name, texts that must appear (separated by |), command
  local name="$1" want="$2" t ok=1; shift 2
  timeout ${CHECK_TIMEOUT:-300} "$dev" "$@" > "$log" 2>&1 || ok=0
  while IFS= read -r t; do grep -qF -- "$t" "$log" || { ok=0; echo "     missing: $t"; }; done < <(tr '|' '\n' <<<"$want")
  if [ "$ok" = 1 ]; then echo "ok   $name"; else
    failed=1; echo "FAIL $name"; tail -40 "$log"
    [ -z "${GITHUB_ACTIONS:-}" ] || echo "::error title=$name::$(tail -c 1500 "$log" | sed 's/%/%25/g' | sed ':a;N;$!ba;s/\n/%0A/g')"
  fi
}
end='ended, exit Some(0), left over: []'
echo "Processor: $(uname -m), page size $(getconf PAGESIZE)"
check "runtime installs from the APK" "missing: []|start test: Some((true, " setup
check "Notepad opens" "class=notepad.exe" tool notepad wait:1500 windows
check "64-bit program: typing, click, sound" "click 1 text=[ok]|audio streams=|$end" run "$w/test64.exe" wait:3000 type:ok wait:1000 click:140,180 wait:3000 windows audio
check "32-bit program: typing, clipboard" "clipboard from guest: Some(\"copy me\")|$end" run "$w/test32.exe" wait:3000 "type:copy me" wait:1500 combo:50,110 wait:1500 combo:37,54 wait:3000 clipget windows
check "controller through XInput" "result=0 buttons=1010 lx=16383 ly=32766|$end" run "$w/padtest.exe" pad:0,0,0 wait:5000 pad:129,0.5,-1 wait:4000 windows
for n in 64 32; do check "$n-bit program: title buttons as in 0.3.0" "client 692x266|total 12" run "$w/caption$n.exe" wait:4500 windows; done
for n in 64 32; do check "$n-bit program asks for 128 sound channels" "asked 128 supported few" run "$w/audiocaps$n.exe" wait:4000 windows; done
# Without a phone GPU, OpenGL and Direct3D are drawn by the processor.
for n in 64 32; do check "$n-bit OpenGL program draws" "llvmpipe centre 6" run "$w/gltest$n.exe" wait:20000 windows; done
check "Direct3D 9 draws without Vulkan" "D3D9 frame" run "$w/d3dtest.exe" wait:60000 windows
check "Direct3D 11 draws without Vulkan" "D3D11 frame" tool 'D:\\d3dtest.exe 11' wait:60000 windows
for n in 64 32; do check "$n-bit .NET Framework program" "dotnet ok $n sum 55" run "$w/dotnet$n.exe" wait:20000 windows; done
check "missing library is named" "reason: nothere.dll is missing" run "$w/missingdll.exe"
check "crash is reported" "reason: The program crashed" run "$w/crash.exe"
check "NSIS installer" 'Sample App\\sample.exe' run "$w/SampleSetup.exe" wait:4000 key:36 wait:8000 key:36 wait:4000
check "MSI installer" 'Sample MSI\\msisample.exe' run "$w/sample.msi"
# The Vulkan bridge, against this computer's software Vulkan driver: it tests the path a phone GPU
# would take, not any GPU. WINOS_VKBRIDGE is the server built by build-vkbridge.sh host.
if [ -n "${WINOS_VKBRIDGE:-}" ]; then
  export WINOS_VK_SOFTWARE=1
  for n in 64 32; do check "bridge, software Vulkan: Direct3D 9, $n-bit" "log says directx=Dxvk1|pixel 60,100" run "$w/d3dtest$n.exe" wait:90000 log:directx=Dxvk1 pixel:60,100,203040 windows; done
  check "bridge, software Vulkan: Direct3D 11" "log says directx=Dxvk1|pixel 60,100" tool 'D:\\d3dtest64.exe 11' wait:90000 log:directx=Dxvk1 pixel:60,100,xx9933 windows
  export WINOS_OPENGL=zink
  for n in 64 32; do check "bridge, software Vulkan: OpenGL through Zink, $n-bit" "GL 3.3 zink|pixel 60,100" run "$w/gltest$n.exe" wait:60000 pixel:60,100,1a3366 windows; done
  WINOS_OPENGL=software check "OpenGL set back to the processor" "llvmpipe centre 6" run "$w/gltest64.exe" wait:20000 windows
  unset WINOS_OPENGL WINOS_VK_SOFTWARE
else
  echo "skip Vulkan bridge checks: set WINOS_VKBRIDGE"
fi
check "environments, backup, restore, components" "backup restores as a new environment|component imported|a fake component is refused" selftest "$tmp/box64-0.4.4-copy.tzst"
rm -rf "$tmp"; exit "$failed"
