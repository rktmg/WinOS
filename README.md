# WinOS

An Android app that installs and runs Windows programs with Wine and Box64. The app logic, display server, sound bridge and interface are written in Rust. About 680 lines of Java connect it to Android.

**Status: 0.6.0, not tested on a phone. On one phone (Mali-G52, Android 16) a Windows installer has run with 0.1.1.** Windows programs were run in Android 15 in a container on an ARM64 server. See [docs/FEATURE_MATRIX.md](docs/FEATURE_MATRIX.md) and [docs/KNOWN_ISSUES.md](docs/KNOWN_ISSUES.md) before relying on anything.

## Requirements

- 64-bit ARM phone, Android 8 or newer, about 1.5 GB of free storage
- Graphics on the chip: Qualcomm Adreno 6xx or 7xx through Turnip. Other chips may work through the phone's Vulkan driver, which is experimental and unverified; otherwise the processor draws, which is too slow for most games. See [docs/COMPATIBILITY.md](docs/COMPATIBILITY.md)

## Layout

| Path | Content |
|---|---|
| `crates/winos-core` | Data model, safe storage, archives, EXE and icon parsing, registry editing |
| `crates/winos-xserver` | X11 display server that Wine draws on |
| `crates/winos-runtime` | Installation, environments, processes, sound, controllers, the service API |
| `crates/winos-ui` | Renderer, design system and all screens |
| `crates/winos-android` | JNI, surfaces, AAudio, render loop |
| `crates/winos-dev` | Runs all of the above on a Linux computer |
| `android/` | Manifest, resources and the Java bridge |
| `resources/runtime` | Bundled Wine, Box64 and drivers with checksums |
| `third_party/` | License texts and LGPL sources |
| `release/` | The finished APK, its checksum and release notes |
| `docs/` | Audit, architecture, licenses, building, testing |

Start with [docs/BUILDING.md](docs/BUILDING.md).
