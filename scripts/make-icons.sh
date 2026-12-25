#!/usr/bin/env bash
# Draws the app icons again after a design change. Commit the result: single pixels can differ
# between processors, so the APK build uses the committed files.
set -euo pipefail; cd "$(dirname "$0")/.."
cargo build --release --locked -q -p winos-dev
d=android/res/drawable-nodpi; mkdir -p "$d"
for k in "background 432" "foreground 432" "status 96" "shortcut 192"; do set -- $k; target/release/winos-dev icon "$1" "$2" "$d/ic_$1.png"; done
