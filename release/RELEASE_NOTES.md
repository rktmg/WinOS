# WinOS 0.4.0

The desktop fits phones held upright and on their side, and you decide how it looks.

- Icons, Dashboard and taskbar no longer overlap, and turning the phone keeps everything open
- Hold an icon to pin, rename, hide or remove it, or drag it to another place. Removing a shortcut never deletes the program
- Hide, collapse or shorten the Dashboard, and show the taskbar with or without names
- Several windows at once. On a phone on its side they can be moved and sized
- The Start menu and dialogs stay above the keyboard
- All of it is in **Settings > Desktop**

It also has everything from 0.3.1: safe backups, restores and resets, working home screen shortcuts, and **Modern Window Appearance**. **Please make new backups:** those of 0.3.0 and earlier can be restored, but may lack files.

Install it over an earlier version: your programs and settings stay, and setup is not needed again. Do not uninstall the earlier version, because Android then deletes everything in WinOS. Wine, Box64 and the other Windows files are the same as in 0.3.1. Tested in Android 15 on an ARM64 server. This version has not been tested on a phone yet.

## Install

Needs a 64-bit ARM phone with Android 8 or newer and about 1 GB of free storage.

1. Check the download: `sha256sum -c SHA256SUMS`
2. Open `WinOS-0.4.0-arm64.apk` on the phone and allow the installation.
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
