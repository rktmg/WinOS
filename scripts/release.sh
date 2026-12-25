#!/usr/bin/env bash
# Complete release: checks, tests, APK, verification, checksum. Result: release/WinOS-<version>-arm64.apk
set -euo pipefail; cd "$(dirname "$0")/.."
scripts/check-secrets.sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
scripts/build-apk.sh
v="$(sed -n 's/.*android:versionName="\([^"]*\)".*/\1/p' android/AndroidManifest.xml)"
mkdir -p release; apk="release/WinOS-$v-arm64.apk"; cp target/apk/WinOS.apk "$apk"
python3 scripts/verify-apk.py "$apk"
(cd release && sha256sum "WinOS-$v-arm64.apk" | tee SHA256SUMS)
