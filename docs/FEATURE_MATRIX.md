# Feature matrix

- **Verified**: observed working with the real ARM64 runtime (Box64 0.4.4 and Wine 10.10) in QEMU user-mode emulation on Linux, or by automated tests where noted. Setup, the file picker, Notepad, 64-bit and 32-bit programs and the failure messages were also checked in Android 15 in a container (`scripts/test-android.sh`). **No row has been verified on a phone yet.**
- **Unverified**: the code is complete, but this path was not exercised end to end.
- **Not implemented**.

## Windows runtime and CPU

| Feature | Status | Evidence or gap |
|---|---|---|
| Runtime install from the APK | Verified | Installed from the signed APK, all files present |
| Launch, close, registry flush, no leftover processes | Verified | Repeated runs, process list empty afterwards |
| 64-bit and 32-bit programs | Verified | `test64.exe`, `test32.exe`, Wine Notepad |
| Box64 version switch | Verified | Imported 0.4.5, log shows 0.4.5 |
| CPU presets | Unverified | Variables are set; only Balanced was run |
| Windows version per environment | Unverified | Registry value is written |
| DLL overrides, environment variables | Unverified | Written and unit tested; effect not observed |
| Several Wine versions | Not implemented | |
| Box86 | Not applicable | 32-bit code runs through WoW64 |

## Graphics

| Feature | Status | Evidence or gap |
|---|---|---|
| 2D programs | Verified | Screenshots |
| Display server presentation for Direct3D 9 and 11 | Verified | DXVK 2.4.1 with software Vulkan, x86 Wine without Box64, about 60 frames per second shown |
| Turnip on Adreno (DXVK, VKD3D) | Unverified | Needs a phone; files and registry selection were checked |
| Direct3D 12 | Unverified | |
| Fallback without Vulkan | Verified | Program gets a normal Direct3D error |
| Screen sizes, scaling | Verified | Scaling in the harness; hardware scaling needs a phone |
| OpenGL programs | Verified in emulation | Mesa llvmpipe on the processor |
| Direct3D 9 to 11 without Vulkan | Verified in emulation | WineD3D over llvmpipe |
| Bridge to the phone's Vulkan driver: Direct3D 9 to 11 | Unverified on phones | Passed against software Vulkan on a computer |
| Zink OpenGL over Vulkan | Unverified on any chip | Passed through the bridge against software Vulkan |
| DirectX 12, Vulkan programs over the bridge | Not implemented | |
| VirGL | Not implemented | |
| Screen effects, magnifier, frame counter, picture in picture | Not implemented | |

## Sound and input

| Feature | Status | Evidence or gap |
|---|---|---|
| Sound from Wine to the bridge | Verified | 32-bit `waveOut` program; protocol test |
| AAudio playback | Unverified | Needs a phone |
| MIDI, PulseAudio | Not implemented | |
| Mouse, keyboard, characters outside the US layout | Verified | Real programs and protocol tests |
| Trackpad and touch gestures | Verified by unit tests | |
| Controllers (XInput) | Verified | Buttons and stick read by a Windows program |
| Physical devices through Android | Unverified | |
| On-screen gamepad and key layouts | Verified by unit tests and rendering | |
| Layout editor, control profiles, `.icp` import | Not implemented | |
| Raw mouse motion | Verified by protocol test | |
| Clipboard in both directions | Verified | Harness; Android side unverified |

## Apps, environments and files

| Feature | Status | Evidence or gap |
|---|---|---|
| Import EXE, icon and version details | Verified | |
| NSIS installer, new programs offered for the library | Verified | Full flow through the interface |
| MSI | Verified | Package installed its file |
| ZIP import | Verified by unit tests | |
| BAT files | Unverified | |
| .NET Framework programs | Verified in emulation | Wine Mono 10.1.0, set up automatically |
| .NET 5 and newer | Not included | Detected by `runtimeconfig.json` and explained |
| Library: search, sort, filter, favorites, grid, list, rename, icon | Verified by automated test | Every control is tapped and its effect compared with 0.1.2 |
| Per-app settings | Verified by automated test | Values are saved; their effect on programs was not observed |
| Home screen shortcuts | Verified | What a shortcut does, in Android 15 in a container; adding one to a home screen was not tested |
| Create, reset, delete environments | Verified | `winos-dev selftest`, tests in `service.rs`; not on a phone |
| Backup and restore | Verified | `winos-dev selftest`, `backup_tests.rs`; not on a phone |
| Uninstall programs | Unverified | Opens Wine's uninstaller |
| Drives C:, D:, Z: | Verified | |
| Drive E: (phone storage) | Unverified | |
| Windows tools (registry editor and others) | Notepad verified, rest unverified | |
| File browser, delete with confirmation, save to phone | Unverified | Deletion limits are unit tested |

## App and maintenance

| Feature | Status | Evidence or gap |
|---|---|---|
| Seven sections, light and dark | Verified | Opened in Android 15; rendered and scrolled at five sizes from 320 x 480 to 1280 x 800 dp |
| Desktop: shortcuts, Dashboard, taskbar and their settings | Verified | `desk_tests.rs`; hide, restore, names and collapse also in Android 15, with a restart |
| Several windows: move, size, minimize, maximize, stacking | Verified by automated test | At five display sizes |
| Turning the display | Verified | Android 15 in a container; not on a phone |
| Settings survive a damaged file | Verified by unit test | |
| Log, report, crash record | Unverified | |
| Component import with validation | Verified | Fake file refused |
| Online updates | Not implemented | Components are imported from files |
| Android service, permissions, file picker, lifecycle | Unverified | |
| Per-program workarounds from Winlator's Java code | Not implemented | |
| Screen reader support | Not implemented | The interface is drawn on a surface |
| Interface languages other than English | Not implemented | |
