# Building

Tested on Ubuntu 24.04 (x86_64) with Rust 1.100.1. Neither Android Studio, the SDK manager nor the NDK is needed.

```bash
sudo apt install clang lld llvm aapt apksigner zipalign dalvik-exchange libandroid-23-java \
     openjdk-21-jdk zstd fonts-liberation python3
rustup component add rust-src

git clone --recurse-submodules https://github.com/brunodev85/winlator ../winlator
scripts/collect-runtime.sh ../winlator
scripts/build-apk.sh            # writes target/apk/WinOS.apk
```

- `toolchain/make-sysroot.sh` creates empty stand-ins for Android's system libraries, so the linker can record them. Set `BIONIC_MAPS` to a folder with `libc.map.txt`, `libm.map.txt` and `libdl.map.txt` from AOSP to verify that every imported function exists on Android 8.
- The Rust standard library is built from source with `-Zbuild-std`. The script sets `RUSTC_BOOTSTRAP=1` for this.
- The first build creates `android/winos-dev.keystore`. **Keep this file**: updates install only when signed with the same key. For a release, use your own key through `WINOS_KEYSTORE` and `WINOS_KEYPASS`.

## Running without a phone

`winos-dev` uses QEMU to run the ARM64 runtime. It writes to `/data/data/com.winosapp`, so run it as root in a disposable machine or container.

```bash
sudo apt install qemu-user-static gcc-mingw-w64 nsis wixl
cargo build --release -p winos-dev
target/release/winos-dev setup
tests/windows/build.sh
target/release/winos-dev run /tmp/wtest/test32.exe wait:1500 "type:hello" shot:/tmp/a.png
target/release/winos-dev ui 1080x2340@2.75 page:runtime shot:/tmp/ui.png
```
