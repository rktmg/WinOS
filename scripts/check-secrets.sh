#!/usr/bin/env bash
# Fails when a key, password or token is tracked, staged or present anywhere in the Git history.
set -euo pipefail; cd "$(dirname "$0")/.."
names='\.(keystore|jks|p12|pfx|pem|pk8|key|password)$|(^|/)(\.env(\..*)?|keystore\.properties|signing\.properties|local\.properties|google-services\.json|id_(rsa|ed25519))$'
files="$( { git ls-files; git diff --cached --name-only; git log --all --name-only --format=; } | sort -u)"
if hit="$(grep -iE "$names" <<<"$files")"; then echo "Forbidden files:"; echo "$hit"; exit 1; fi
pat='-----BEGIN [A-Z ]*PRIVATE KEY-----|gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{30,}|AKIA[0-9A-Z]{16}|AIza[0-9A-Za-z_-]{35}|xox[baprs]-[0-9A-Za-z-]{10,}|sk-[A-Za-z0-9_-]{20,}|-(store|key)pass +[A-Za-z0-9]{4,}|KEYPASS:-[^}]'
bad=0
for c in $(git rev-list --all) --cached; do
  if git grep -InE -e "$pat" "$c" -- . ':!scripts/check-secrets.sh' 2>/dev/null; then bad=1; fi
done
# Keystores can hide behind another name: look at the first bytes (JKS and PKCS#12).
while read -r f; do
  [ -f "$f" ] || continue
  h="$(head -c 4 "$f" | od -An -tx1 | tr -d ' \n')"
  case "$h" in feedfeed*|3082*) echo "Looks like a key store: $f"; bad=1 ;; esac
done < <(git ls-files)
[ "$bad" = 0 ] && echo "No keys or credentials in $(git ls-files | wc -l) tracked files and $(git rev-list --all --count) commits"
exit "$bad"
