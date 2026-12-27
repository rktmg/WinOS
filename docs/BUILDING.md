# Building

Tested on Ubuntu 24.04 (x86_64) with Rust 1.100.1. Neither Android Studio, the SDK manager nor the NDK is needed.

```bash
sudo apt install clang lld llvm aapt apksigner zipalign dalvik-exchange libandroid-23-java git libvulkan-dev libx11-dev mesa-vulkan-drivers \
     openjdk-21-jdk zstd fonts-liberation python3
rustup component add rust-src

git clone https://github.com/rktmg/WinOS && cd WinOS
scripts/build-apk.sh            # writes target/apk/WinOS.apk
```

The same through Gradle: `./gradlew assembleRelease`, `./gradlew check`, `./gradlew release`. Gradle only starts the scripts. There is no Android Gradle plug-in, so Android Studio's own Run button does not work.

## The Vulkan bridge

`build-apk.sh` builds `libwinosvk.so` against Android's C library headers, which it fetches into `target/bionic` (or set `BIONIC` to the `libc` folder of a checkout). `tests/vulkan/run.sh` tests both halves against this computer's Vulkan driver. The guest driver is committed as `resources/runtime/vkbridge-1.tzst`; rebuild it with `scripts/build-vkguest.sh` (needs `aarch64-linux-gnu-gcc` and ARM64 X11 headers).

## Signing

- Without a key, the script creates `android/winos-dev.keystore` and a random password in `android/winos-dev.password`. Git ignores both. **Keep a private copy of both**: Android installs an update only when it is signed with the same key.
- To use your own key: `WINOS_KEYSTORE=/path/key.keystore WINOS_KEYPASS=... scripts/build-apk.sh`. The alias must be `winos`.

## Reproducing a release

Use the Rust version in `toolchain/rust-version.txt`, then compare:

```bash
scripts/build-apk.sh
python3 scripts/verify-apk.py release-download.apk target/apk/WinOS.apk
```

Every file in the APK must match. For the icons, the script compares the images, because their compression depends on the installed zlib version. GitHub Actions makes this comparison on another computer. The icons are committed files: run `scripts/make-icons.sh` only after changing their design. Only the signature differs, because the private key is not in the repository. For the same reason the SHA-256 of the whole file matches only for the owner of the key.

## Runtime files

`resources/runtime` contains the bundled Wine, Box64 and drivers. To recreate them from upstream:

```bash
git clone https://github.com/brunodev85/winlator ../winlator
git -C ../winlator checkout 21fb449e9792825dfbaa220c307c0da7f18d074d
git -C ../winlator submodule update --init
scripts/collect-runtime.sh ../winlator
```

- `toolchain/make-sysroot.sh` creates empty stand-ins for Android's system libraries, so the linker can record them. Set `BIONIC_MAPS` to a folder with `libc.map.txt`, `libm.map.txt` and `libdl.map.txt` from AOSP to verify that every imported function exists on Android 8.
- The Rust standard library is built from source with `-Zbuild-std`. The script sets `RUSTC_BOOTSTRAP=1` for this.

## GitHub Actions

`.github/workflows/build.yml` runs on every push to `main`: secret scan, lints, tests, APK build, comparison with the released APK, and then real Windows programs on an ARM64 machine. Download the ZIP from the **WinOS** artifact at the bottom of a run. If the source has changed since the released APK, that ZIP holds a build with a throwaway signature, which does not install over an earlier version. The signing key is never stored on GitHub.

`scripts/package.sh` creates the same ZIP on your computer.

## Running without a phone

`winos-dev` uses QEMU to run the ARM64 runtime. It writes to `/data/data/com.winosapp`, so run it as root in a disposable machine or container.

```bash
sudo apt install qemu-user-static gcc-mingw-w64 nsis wixl
cargo build --release -p winos-dev
target/release/winos-dev setup
# The OpenGL library and Wine Mono are in resources/runtime. To rebuild them: scripts/build-mesa.sh, scripts/collect-mono.sh
tests/windows/build.sh
target/release/winos-dev run /tmp/wtest/test32.exe wait:1500 "type:hello" shot:/tmp/a.png
target/release/winos-dev ui 1080x2340@2.75 page:runtime shot:/tmp/ui.png
scripts/test-runtime.sh target/apk/WinOS.apk    # all Windows program checks at once
```
