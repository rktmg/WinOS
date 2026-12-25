# Audit of Winlator

Audited: `brunodev85/winlator` at `21fb449` (10 December 2026) with submodules `winlator-app` `d8a1a25` (version 11.3, code 34), `vortek` `4e0d790` and `gladio` `95b09fa`. The Java code (278 files, about 35,000 lines) was inventoried completely. Launch, installation, environments, X server dispatch, audio, input, controllers and DirectX setup were read in detail. Renderer internals (`virglrenderer`, `vortekrenderer`, `gladiorenderer`) were inventoried but not read line by line.

Paths are relative to `app/src/main/java/com/winlator` in `winlator-app`.

## How an app starts in Winlator

1. `RootFSInstaller` unpacks `rootfs.tzst` (glibc 2.39, Wine 10.10, libraries) into the app's private files.
2. `ContainerManager` creates a Wine prefix from `container_pattern.tzst` and copies shared DLLs listed in `common_dlls.json`.
3. `XServerDisplayActivity` installs DirectX and driver files, edits the registry, then starts socket servers for shared memory, X11, sound and rendering.
4. `GuestProgramLauncherComponent` runs `box64 wine explorer /desktop=... winhandler.exe <program>`.

The ELF interpreter and library paths contain `/data/data/com.winlator/files/rootfs`. Any other package id must patch them.

## Subsystems

| Subsystem | What it does and how | Files | Native needs | WinOS approach |
|---|---|---|---|---|
| App shell | Activities and fragments for containers, shortcuts, settings | `MainActivity`, `*Fragment` | none | New Rust interface |
| Runtime install | Versioned unpacking with progress | `xenvironment/RootFSInstaller`, `core/TarCompressorUtils` | zstd-jni | `winos-core::archive`, `install`; path checks, atomic marker, patched ids |
| Containers | Prefix per container, "active" one is linked | `container/*`, `core/WineUtils` | none | `environment`; direct `WINEPREFIX`, no switching link |
| Launch and lifecycle | `ProcessBuilder`, reflection for pids, suspend on pause | `core/ProcessHelper`, `GuestProgramLauncherComponent` | none | `session`, `process` |
| Wine versions | Extra Wine builds can be installed | `core/WineInstaller`, `WineInfo` | none | Not implemented |
| Box64 | Three builds, presets, per-program rc file | `box64/*`, `assets/box64` | Box64 | Reused binary, own preset selection |
| Box86 | Not present in 11.3. 32-bit programs use Wine's WoW64 on Box64 | none | none | Same |
| X11 server | Java server over a Unix socket | `xserver/*`, `xconnector/*` | small C helper | New Rust server written from the protocol specification |
| Shared memory | Socket replaces System V shm in patched glibc | `sysvshm/*`, `glibc_patches/` | ashmem | `xserver::shm`, `ASharedMemory` |
| Compositing | OpenGL renderer, effects, magnifier | `renderer/*` | GLES | Software composition, hardware scaling |
| Turnip | Vulkan driver for Adreno inside the guest | `assets/graphics_driver/turnip-*` | Mesa | Reused binary |
| Vortek | Forwards Vulkan to the Android driver | `vortek/`, `cpp/vortekrenderer` | host renderer in C | Not implemented |
| VirGL, Zink, Gladio | OpenGL paths | `cpp/virglrenderer`, `gladio/` | host renderers, GLX | Not implemented |
| DXVK, D8VK, D7VK, VKD3D, WineD3D, cnc-ddraw | DLLs copied into the prefix | `XServerDisplayActivity.extractDXWrapperFiles` | none | DXVK, VKD3D and WineD3D; others not implemented |
| ALSA sound | Plug-in talks to an app socket | `alsaserver/*`, `android_alsa/` | none | `runtime::audio` with AAudio |
| PulseAudio | Alternative sound server | `PulseAudioComponent` | PulseAudio build | Not implemented |
| MIDI | FluidSynth with a sound font | `winhandler/MIDIHandler` | FluidSynth | Not implemented |
| Touch and mouse | Trackpad gestures, capture | `widget/TouchpadView` | none | `ui::play::Mouse` |
| On-screen controls | Editable profiles, 3 bundled, `.icp` files | `inputcontrols/*` | none | Two fixed layouts |
| Controllers | UDP protocol to patched Wine | `winhandler/GamepadHandler` | none | `runtime::gamepad` |
| Guest helper | `winhandler.exe`: task list, affinity, clipboard, URL opening | `winhandler/*` | closed helper binary | Not used; `/proc` and X11 instead |
| Registry | Text editor for `.reg` hives | `core/WineRegistryEditor` | none | `core::registry` |
| Files | File manager for containers | `ContainerFileManagerFragment` | none | Files section |
| Shortcuts | `.desktop` files with per-app settings, home screen pins | `container/Shortcut` | none | Library entries |
| Components | Downloads Box64, DXVK and others | `core/GeneralComponents`, `installable_components/` | none | Import from file |
| Workarounds | Fixes for named programs | `core/Win32AppWorkarounds`, `default.box64rc` | none | rc file reused, Java fixes not implemented |
| Diagnostics | Debug dialog, HUD, log file | `DebugDialog`, `FrameRating` | none | Diagnostics section, log; no HUD |
| Background | Foreground service, picture in picture | `services/ForegroundService` | none | `SessionService`; no picture in picture |
| Backup | None found for containers | none | none | Added |
| Tests, CI | No unit tests of substance, no CI workflow in the repository | `.github` | none | Added tests |

## Findings that shaped WinOS

- **Target SDK 28 is a requirement**, not neglect. Android blocks running files from private storage for newer targets.
- **Files that WinOS must not ship**: Winlator's archives include Microsoft fonts (`arial.ttf` and others), `mfc42.dll` and native Microsoft DLLs under `wincomponents/`. WinOS leaves them out and uses Liberation fonts.
- **Tar links leave the root**: `container_pattern.tzst` contains a `z:` link to an absolute path. WinOS drops such links and creates drives itself.
- **Name server addresses** are fixed to 8.8.8.8 in the runtime's `resolv.conf`.
