# WinOS 0.1.2

Fixes a crash at start in programs that ask for many sound channels, such as NextStudio, and no longer blames missing 3D graphics for crashes. Install it over an earlier version: your programs and settings stay, and setup is not needed again. Tested in Android 15 on an ARM64 server. This version has not been tested on a phone yet.

## Install

Needs a 64-bit ARM phone with Android 8 or newer and about 1 GB of free storage.

1. Check the download: `sha256sum -c SHA256SUMS`
2. Open `WinOS-0.1.2-arm64.apk` on the phone and allow the installation.
3. Tap **Set up now**, then open Runtime > Notepad as a first test.

Play Protect may warn about the older target version. Wine needs it, see `docs/ANDROID_SETUP.md`.

## Included

- Install and run EXE, MSI and ZIP programs, 32-bit and 64-bit
- App library, separate environments, backup and restore
- Display, sound, clipboard, touch, keyboard, mouse and controller support
- Wine 10.10, Box64 0.4.4, DXVK 2.4.1 and 1.10.3, VKD3D 2.14.1, Turnip 26.2.0

## Limits

- 3D games need Qualcomm Adreno 6xx or 7xx graphics, and this path is untested on hardware
- No OpenGL. .NET programs need Wine Mono, which is not included
- Sound output, file picker, soft keyboard and background behaviour are untested on hardware
- Signed with a development key

Full lists: `docs/FEATURE_MATRIX.md` and `docs/KNOWN_ISSUES.md`.
