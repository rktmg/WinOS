"""Prints the system calls that Android 16 allows for apps on arm64, from bionic's own lists (as genseccomp.py does)."""
import re, sys, os
d = sys.argv[1]
def names(f):
    out = set()
    for l in open(os.path.join(d, f)):
        l = re.sub(r"/\*.*?\*/", "", l.split("#")[0]).strip()
        m = re.match(r"(?:.*?[\s*])??([\w:]+)\s*\((.*)\)\s*(\S+)\s*$", l)
        if not m: continue
        a = m[3].split(",")
        if not {"all", "lp64", "arm64"} & set(a): continue
        out.add(m[1].split(":")[1] if ":" in m[1] else m[1])
    return out
ok = names("SYSCALLS.TXT") | names("SECCOMP_ALLOWLIST_COMMON.TXT") | names("SECCOMP_ALLOWLIST_APP.TXT")
ok -= names("SECCOMP_BLOCKLIST_COMMON.TXT") | names("SECCOMP_BLOCKLIST_APP.TXT")
print("\n".join(sorted(ok)))
