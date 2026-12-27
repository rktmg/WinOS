#!/usr/bin/env python3
"""Fail if a shared library imports anything that Android does not export at minSdk.
usage: check-symbols.py lib.so MIN_API bionic_map_dir"""
import re, subprocess, sys
lib, api, maps = sys.argv[1], int(sys.argv[2]), sys.argv[3]
avail = {}
for name in ("libc", "libm", "libdl"):
    section_api = 0
    for line in open(f"{maps}/{name}.map.txt"):
        code, _, tags = line.partition("#")
        code = code.strip()
        m = re.match(r"^(\w+)\s*\{", code)
        if m:
            t = re.search(r"introduced(?:-arm64)?=(\d+|\w+)", tags)
            section_api = int(t.group(1)) if t and t.group(1).isdigit() else (99 if t else 0)
            if "PRIVATE" in m.group(1) or "PLATFORM" in m.group(1): section_api = 99
            continue
        m = re.match(r"^([A-Za-z_]\w*);", code)
        if not m: continue
        t = re.search(r"introduced-arm64=(\w+)", tags) or re.search(r"introduced=(\w+)", tags)
        a = section_api
        if t: a = int(t.group(1)) if t.group(1).isdigit() else 99
        if re.search(r"\b(arm|x86|x86_64|arm x86)\b\s*$", tags.strip()) and "arm64" not in tags: a = 99
        avail[m.group(1)] = min(a, avail.get(m.group(1), 99))
# NDK symbols used directly by WinOS, with the API level documented in the NDK reference.
ndk = {"__android_log_write": 3, "ASharedMemory_create": 26, "AHardwareBuffer_allocate": 26, "AHardwareBuffer_release": 26, "__android_log_print": 3, "ANativeWindow_fromSurface": 9, "ANativeWindow_release": 9,
       "ANativeWindow_setBuffersGeometry": 9, "ANativeWindow_lock": 9, "ANativeWindow_unlockAndPost": 9,
       "ANativeWindow_getWidth": 9, "ANativeWindow_getHeight": 9, "ANativeWindow_acquire": 9}
aaudio = "createStreamBuilder|convertResultToText|StreamBuilder_(setFormat|setChannelCount|setSampleRate|setPerformanceMode|setBufferCapacityInFrames|setSharingMode|setDirection|openStream|delete)|Stream_(requestStart|requestPause|requestFlush|requestStop|close|write|getBufferCapacityInFrames|setBufferSizeInFrames|getFramesPerBurst|getXRunCount|getState|getSampleRate|getFramesRead|getChannelCount|getFormat|waitForStateChange)"
und = [l.split() for l in subprocess.check_output(["llvm-nm", "-D", "--undefined-only", lib], text=True).splitlines()]
bad = 0
for parts in und:
    kind, sym = parts[-2], parts[-1].split("@")[0]
    if kind == "w": continue
    if sym in ndk and ndk[sym] <= api: continue
    if re.fullmatch(f"AAudio_?({aaudio})", sym) and api >= 26: continue
    if avail.get(sym, 99) <= api: continue
    print("MISSING", sym, "needs API", avail.get(sym, "unknown")); bad += 1
print(f"{len(und)} imports checked against API {api}: {'OK' if not bad else str(bad) + ' missing'}")
sys.exit(bool(bad))
