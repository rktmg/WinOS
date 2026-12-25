# Dependencies

## Runtime files in the APK

| Component | Version | Source |
|---|---|---|
| Wine | 10.10 (Winlator build) | `rootfs.tzst` |
| glibc | 2.39 with Android patches | `rootfs.tzst` |
| GStreamer, GnuTLS, X.Org libraries, FreeType, others | as built by Winlator | `rootfs.tzst` |
| Box64 | 0.4.4 | `box64-0.4.4.tzst` |
| DXVK | 2.4.1 and 1.10.3 | `dxvk-*.tzst` |
| VKD3D | 2.14.1 | `vkd3d-2.14.1.tzst` |
| Mesa Turnip | 26.2.0 | `turnip-26.2.0.tzst` |
| ALSA plug-in, DMZ cursors | from Winlator | `extras.tzst` |
| Liberation fonts | 2.x | Ubuntu `fonts-liberation` |

The files are in `resources/runtime` with checksums in `SHA256SUMS`. `scripts/collect-runtime.sh` recreates them, byte for byte, from Winlator commit `21fb449`.

## Rust crates used in the app

`serde`, `serde_json`, `thiserror`, `libc`, `memchr`, `ruzstd`, `tar`, `flate2`, `sha2` (checksums of backups), `zip`, `png`, `ab_glyph`, `tiny-skia`, `svgtypes`, `jni-sys`. All are pure Rust, so no C compiler for Android is needed. `x11rb` is used in tests only. Exact versions are in `Cargo.lock`.

## Assets

Inter (fonts) and Fluent UI System Icons (50 icons as paths).
