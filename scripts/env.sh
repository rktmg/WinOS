# Source this file: environment for building the Android library without the NDK.
_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WINOS_STUBS="${WINOS_STUBS:-$_root/target/android-stubs}"
[ -f "$WINOS_STUBS/libunwind.a" ] || "$_root/toolchain/make-sysroot.sh" "$WINOS_STUBS"
export RUSTC_BOOTSTRAP=1 CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=clang
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-Clink-arg=--target=aarch64-linux-android26 -Clink-arg=-nostdlib -Clink-arg=-fuse-ld=lld -Clink-arg=-L$WINOS_STUBS -Clink-arg=-Wl,-z,max-page-size=16384 -Clink-arg=-Wl,-soname,libwinos.so -Clink-arg=-Wl,--no-as-needed,-lc,-lm,-ldl,-llog,-landroid,-laaudio"
