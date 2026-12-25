#!/usr/bin/env python3
"""Writes the license texts of all Rust crates in the Android library to third_party/licenses/rust-crates.txt."""
import json, pathlib, subprocess
root = pathlib.Path(__file__).resolve().parent.parent
tree = subprocess.check_output(["cargo", "tree", "-p", "winos-android", "--target", "aarch64-linux-android", "-e", "normal",
    "--prefix", "none", "--format", "{p}"], text=True, cwd=root)
used = {tuple(l.split()[:2]) for l in tree.splitlines() if l.strip()}
meta = json.loads(subprocess.check_output(["cargo", "metadata", "--format-version", "1", "--locked"], text=True, cwd=root))
out, seen = [], {}
for p in sorted(meta["packages"], key=lambda p: (p["name"], p["version"])):
    if (p["name"], "v" + p["version"]) not in used or p["name"].startswith("winos-"):
        continue
    out.append(f"{'=' * 78}\n{p['name']} {p['version']}\nLicense: {p['license']}\nSource: {p['repository'] or 'crates.io'}\n")
    for f in sorted(pathlib.Path(p["manifest_path"]).parent.iterdir()):
        if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE")):
            text = f.read_text(errors="replace").strip()
            if text in seen:
                out.append(f"[{f.name}: same text as {seen[text]}]\n")
            else:
                seen[text] = f"{p['name']} {f.name}"
                out.append(f"--- {f.name}\n{text}\n")
(root / "third_party/licenses/rust-crates.txt").write_text("\n".join(out))
print(sum(1 for o in out if o.startswith("=")), "crates")
