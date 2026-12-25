#!/usr/bin/env bash
# Packs the APK, its checksum, the release notes and the complete source into dist/WinOS-<version>.zip.
# usage: package.sh [APK]. The same commit and APK always give the same ZIP.
set -euo pipefail; cd "$(dirname "$0")/.."
v="$(sed -n 's/.*android:versionName="\([^"]*\)".*/\1/p' android/AndroidManifest.xml)"
mkdir -p dist; python3 - "${1:-release/WinOS-$v-arm64.apk}" "$v" <<'P'
import hashlib, os, re, subprocess, sys, zipfile
apk, v = sys.argv[1:]
out, top, name = f"dist/WinOS-{v}.zip", f"WinOS-{v}/", f"WinOS-{v}-arm64.apk"
data = open(apk, "rb").read()
tracked = subprocess.check_output(["git", "ls-files", "-z"], text=True).split("\0")[:-1]
assert not [f for f in tracked if re.search(r"\.(keystore|jks|p12|pfx|pem|key|pk8|password)$", f)]
with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
    def add(n, b, mode=0o644, store=False):
        i = zipfile.ZipInfo(top + n, (2026, 1, 1, 0, 0, 0)); i.external_attr = (0o100000 | mode) << 16
        i.compress_type = zipfile.ZIP_STORED if store else zipfile.ZIP_DEFLATED
        z.writestr(i, b)
    add(name, data, store=True)
    add("SHA256SUMS", f"{hashlib.sha256(data).hexdigest()}  {name}\n")
    add("RELEASE_NOTES.md", open("release/RELEASE_NOTES.md", "rb").read())
    for f in sorted(tracked):
        if not f.endswith(".apk"):
            add("source/" + f, open(f, "rb").read(), 0o755 if os.access(f, os.X_OK) else 0o644, f.endswith((".tzst", ".png")))
print(hashlib.sha256(open(out, "rb").read()).hexdigest(), "", out)
P
