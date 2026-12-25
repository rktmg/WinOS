#!/usr/bin/env python3
"""Checks an APK, and optionally that a second one was built from the same source.
usage: verify-apk.py WinOS.apk [other.apk]   (signatures are ignored in the comparison)"""
import hashlib, re, struct, subprocess, sys, zipfile

def run(*a):
    return subprocess.run(a, capture_output=True, text=True).stdout

def content(path):
    with zipfile.ZipFile(path) as z:
        bad = z.testzip()
        assert bad is None, f"damaged entry {bad}"
        return {i.filename: (hashlib.sha256(z.read(i)).hexdigest(), i.file_size) for i in z.infolist()
                if not re.match(r"META-INF/(MANIFEST\.MF|.*\.(SF|RSA|DSA|EC))$", i.filename)}

apk = sys.argv[1]
files = content(apk)
badging = run("aapt", "dump", "badging", apk)
def field(k):
    m = re.search(rf"{k}[:=]'?([^' \n]+)", badging)
    return m and m.group(1)
with zipfile.ZipFile(apk) as z:
    lib = z.read("lib/arm64-v8a/libwinos.so")
    dex = z.read("classes.dex")
machine, kind = struct.unpack_from("<H", lib, 18)[0], struct.unpack_from("<H", lib, 16)[0]
checks = {
    "package is com.winosapp": field("package: name") == "com.winosapp",
    "minimum Android 8 (API 26)": field("sdkVersion") == "26",
    "target API 28": field("targetSdkVersion") == "28",
    "not debuggable": "application-debuggable" not in badging,
    "only ARM64 native code": {f.split("/")[1] for f in files if f.startswith("lib/")} == {"arm64-v8a"},
    "libwinos.so is an AArch64 shared library": lib[:4] == b"\x7fELF" and machine == 183 and kind == 3,
    "classes.dex is valid": dex[:4] == b"dex\n" and struct.unpack_from("<I", dex, 32)[0] == len(dex),
    "runtime archives are included": all(f"assets/runtime/{f}.tzst" in files for f in ("rootfs", "prefix", "box64-0.4.4", "dxvk-2.4.1", "turnip-26.2.0")),
    "license texts are included": "assets/licenses/LGPL-2.1.txt" in files,
    "no signing keys inside": not any(re.search(r"\.(keystore|jks|p12|pem|pk8)$", f) for f in files),
}
sig = run("apksigner", "verify", "--verbose", "--print-certs", "--min-sdk-version", "26", apk)
checks["signature verifies"] = "Verifies" in sig and "Verified using v2 scheme (APK Signature Scheme v2): true" in sig
if len(sys.argv) > 2:
    other = content(sys.argv[2])
    diff = sorted(f for f in files.keys() | other.keys() if files.get(f) != other.get(f))
    checks["same content as " + sys.argv[2]] = not diff
    for f in diff:
        print("differs:", f)
for k, ok in checks.items():
    print("ok  " if ok else "FAIL", k)
print("version", field("versionName"), "code", field("versionCode"))
print("\n".join(l for l in sig.splitlines() if re.search(r"scheme \(|certificate (DN|SHA-256)|key (algorithm|size)", l)))
print("size", len(open(apk, "rb").read()), "bytes")
print("sha256", hashlib.sha256(open(apk, "rb").read()).hexdigest())
sys.exit(not all(checks.values()))
