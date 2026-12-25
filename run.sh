pip install -q pillow --break-system-packages
export SHOTS=1; winos/scripts/test-android.sh winos/release/WinOS-0.1.1-arm64.apk . winos/release/WinOS-0.1.0-arm64.apk
