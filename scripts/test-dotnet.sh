#!/usr/bin/env bash
# Publishes a small self-contained program for .NET 5, 6, 7 and 8 and starts each one in WinOS.
# usage: test-dotnet.sh WinOS.apk   (after test-runtime.sh, which installs the runtime)
# Needs the .NET SDK and access to nuget.org. A result is a report about that one program, nothing more.
set -uo pipefail
apk="$(realpath "${1:?APK}")"; cd "$(dirname "$0")/.."
dev="${WINOS_DEV:-$PWD/target/release/winos-dev}"; export WINOS_ASSETS="$apk"; tmp="$(mktemp -d)"
for v in 5 6 7 8; do
  p="$tmp/net$v"; mkdir -p "$p"
  cat > "$p/netcore$v.csproj" <<P
<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup>
    <TargetFramework>net$v.0</TargetFramework><OutputType>WinExe</OutputType><RuntimeIdentifier>win-x64</RuntimeIdentifier>
    <SelfContained>true</SelfContained><PublishSingleFile>true</PublishSingleFile><IncludeNativeLibrariesForSelfExtract>true</IncludeNativeLibrariesForSelfExtract>
    <CheckEolTargetFramework>false</CheckEolTargetFramework>
  </PropertyGroup>
</Project>
P
  cat > "$p/Program.cs" <<'P'
using System;
using System.Linq;
using System.Runtime.InteropServices;
class Program {
    [DllImport("user32", CharSet = CharSet.Unicode)] static extern int MessageBoxW(IntPtr window, string text, string title, uint kind);
    static void Main() {
        var sum = Enumerable.Range(1, 10).Sum();
        MessageBoxW(IntPtr.Zero, "started", "netcore " + Environment.Version.Major + " sum " + sum, 0);
    }
}
P
  if ! dotnet publish "$p/netcore$v.csproj" -c Release -o "$p/out" > "$p/build.log" 2>&1; then
    echo "skip .NET $v: could not be built here"; tail -5 "$p/build.log"; continue
  fi
  if timeout 300 "$dev" run "$p/out/netcore$v.exe" wait:45000 windows > "$p/run.log" 2>&1 && grep -qF "netcore $v sum 55" "$p/run.log"; then
    echo "ok   .NET $v self-contained program"
  else
    echo "FAIL .NET $v self-contained program"; tail -15 "$p/run.log"
  fi
done
rm -rf "$tmp"
