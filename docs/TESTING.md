# Testing

## 0.6.0

Three kinds of result, kept apart. **No physical phone and no real graphics chip was used for any of them.**

### This computer (x86_64, QEMU user mode as ARM64, software Vulkan from Mesa lavapipe)

| Check | Result |
|---|---|
| `cargo test --workspace`, `cargo clippy` | passed, no warnings |
| `tests/vulkan/run.sh` (both halves of the bridge) | passed: 30 frames with the expected colours |
| `scripts/test-runtime.sh`, earlier checks | passed, except 64-bit OpenGL and processor Direct3D 9, which ran out of time in emulation and passed with a longer wait |
| Direct3D 9 (32 and 64-bit) and 11 through the bridge | passed: DXVK 1.10.3, picture checked |
| OpenGL through Zink over the bridge (32 and 64-bit) | passed: OpenGL 3.3, picture checked |

The bridge results show that the path works against a software driver. They say nothing about a Mali, PowerVR, Xclipse or Adreno driver.

### GitHub Actions

Run 52064077003 (27 December 2026), every job passed. No graphics chip in either machine.

- **ARM64 Linux server:** all program checks, including Direct3D 9 and 11 and Zink OpenGL through the bridge against software Vulkan.
- **Android 15 in a container:** all checks. It has no Vulkan GPU, so the bridge did not draw anything on Android.
- **.NET:** one small self-contained program each for .NET 5, 6, 7 and 8 (x64) started and showed its message box. This is not a claim for other .NET programs, Windows Forms or WPF on these versions, or an installed .NET runtime.

### Real device

None for 0.6.0. To verify a chip: install, open Runtime and note the Vulkan line, run a Direct3D 9 and 11 program and, if offered, an OpenGL program with Zink, and send the diagnostics report with screenshots.

## Results for 0.3.0

| Check | Result |
|---|---|
| `cargo test --workspace` | 75 passed |
| Random requests to the X server | 60 seeds, no crash (two bugs found and fixed) |
| `cargo clippy --workspace --all-targets` | no warnings |
| Imports of `libwinos.so` against Android 8 | 136 checked, none missing |
| Runtime install from the signed APK | passed |
| Second build from a fresh clone in another folder | every file in the APK identical |
| Build on GitHub Actions | see the latest run, which compares it with the released APK |

## Windows programs

Environment for the table: x86_64 Linux, QEMU 8.2 user mode as ARMv8 processor, no GPU. `scripts/test-runtime.sh` repeats the rows without Direct3D, and GitHub Actions runs it on a real ARM64 Linux server (passed on 25 December 2026). That is not Android and not a phone. **No phone was available**, so no Android version, SoC or GPU is listed.

| Program | Type | Runtime | Result |
|---|---|---|---|
| Wine Notepad | 64-bit GUI | Box64 0.4.4, Wine 10.10 | Opens, takes focus, closes cleanly |
| `test64.exe` | 64-bit GUI | same, and Box64 0.4.5 | Opens, typed text appears |
| `test32.exe` | 32-bit GUI, sound | same | Typing, backspace, click, tone, copy and paste work |
| `SampleSetup.exe` | NSIS installer | same | Installs, new program is offered for the library |
| `sample.msi` | Windows Installer | same | Installs its file |
| `padtest.exe` | XInput | same | Buttons and stick are read correctly |
| `d3dtest.exe`, `d3dtest.exe 11` | Direct3D 9 and 11 | 0.5.0 APK, ARM64 runtime in QEMU, no Vulkan | Draw through WineD3D and llvmpipe; the first start needed more than 20 s for the first 30 frames |
| `gltest64.exe`, `gltest32.exe` | OpenGL | same | Triangle drawn, renderer llvmpipe |
| `dotnet64.exe`, `dotnet32.exe` | .NET Framework, Windows Forms | same, Wine Mono 10.1.0 | Window opens |
| 0.4.0 setup, then 0.5.0 setup | Upgrade | same | A file in the environment stayed |
| `d3dtest.exe` | Direct3D 9 | x86 Wine 10.10, DXVK 2.4.1, llvmpipe | Rotating triangle, 14,070 frames in 35 s |
| `d3dtest.exe 11` | Direct3D 11 | same | 14,220 frames in 35 s |

**0.5.0 in GitHub Actions** (27 December 2026): 19 of 19 program checks passed on an ARM64 Linux server, and 43 of 43 checks in Android 15 in a container. One Android run failed from the third file opened through the file picker onwards; the same build passed all checks when run again. The cause is not known.

The first start takes about 25 seconds in emulation. This says nothing about the speed on a phone.

## First test on a phone

1. Install, open, tap **Set up now**. Note time and any error.
2. Runtime > Notepad. Type, open the menu, close it from the session bar.
3. Import a small program, then an installer.
4. Check sound, soft keyboard, rotation, switching to another app and back.
5. On Adreno 6xx or 7xx: a small Direct3D 9 or 11 game.
6. On any phone: a .NET Framework program, an OpenGL program and, without Adreno, a Direct3D 9 program. `tests/windows/build.sh` builds `dotnet64.exe`, `gltest64.exe` and `d3dtest.exe`.
6. Diagnostics > Share report, and record the results in `COMPATIBILITY.md`.

## Interface

| Check | Result |
|---|---|
| Actions of 0.1.2 that still exist | 1,711 of 1,711 |
| Every screen at five display sizes, both themes, scrolled | nothing leaves the display, no crash |
| Windows: minimize, restore, maximize, close, move | passed |
| Drawing one full screen at 1080 x 2340 on a computer | 5 to 18 ms, 0.1.2 needed 17 to 40 ms |
| Every section opened by touch in Android 15, light and dark | passed |

On a phone the ten settings categories were a strip above every category. They are now a list one step back. The **More** panel became the Start menu. These are the only changes of position the test allows.

## Desktop (0.4.0)

`cargo test -p winos-ui desk_tests` drives the real interface with taps, drags and long presses, on displays from 320 x 560 to 1280 x 800 dp and with the camera, status bar and gesture bar of a 1080 x 2460 phone. It covers: no overlap of icons, Dashboard and taskbar in every size and spacing with 0, 3 and 40 programs; windows inside their area; the end of every list; turning with open, minimized and maximized windows; hidden and collapsed Dashboard; each Dashboard section; every entry of the shortcut menu, with the program's file and library compared before and after; dragging; saving; both taskbar modes with every button; moving, sizing and stacking windows; and the soft keyboard. `model.rs` tests the saved data.

Drawing the desktop at 2460 x 1080 takes 8 ms on the test computer, and 10 ms with three windows.

## Android

`scripts/test-android.sh` installs the APK in Android 15 (redroid, ARM64) and uses the real interface: setup, Diagnostics test, Downloads, 64-bit and 32-bit programs, a program with a missing DLL, and every section in both themes. GitHub Actions runs it on every push.

Differences from a phone: no SELinux, no vendor changes (such as HyperOS battery rules), software graphics, no sound hardware. The system-call filter of Android 16 is added by the test (`tests/android`).

Checked once by hand on 25 December 2026, not part of the automatic runs: update from 0.1.0 with user files kept, leaving the app while a program starts, locking the screen, and the same runtime on a kernel with 39-bit addresses and as Cortex-A53 and Cortex-A55.

## Backup, restore and reset (stage 1)

Automatic: `cargo test -p winos-core backup` and `cargo test -p winos-runtime service`. A disk that is really full: `mount -t tmpfs -o size=20m tmpfs /mnt/small`, then `WINOS_TEST_DISK=/mnt/small cargo test -p winos-core -- --ignored full_disk`.

With the real Wine files, by hand with `winos-dev task backup|restore|keep|erase` on 26 December 2026 (x86_64 Linux, QEMU):

| Test | Result |
|---|---|
| Environment with a 1.3 GB file and a 700 MB sparse file: backup, restore, `sha256sum` of every file | All equal; the sparse file still uses 1 MB |
| Cancel during backup, restore and reset | Nothing changed, nothing left behind |
| Reset killed at 80 moments, then started again | Personal files and Windows files complete every time, nothing left behind |
| Backup and restore killed, then started again | Half files removed, environments unchanged |
| One changed bit in a 1.5 GB backup | Refused, environments unchanged |
| Notepad in a restored environment, and in one after a reset | Opens and closes normally |

On Android 15 in a container (`scripts/test-android.sh`, part of every CI run), through the real interface and Android's file picker: backup, the copy in Downloads, damaged backup, restore with a comparison of every hash and mode, both kinds of reset, Cancel in the middle of all three, and WinOS killed in the middle of all three. The environment has a file of 1.1 GB that is mostly a hole.

Not tested on a phone.
