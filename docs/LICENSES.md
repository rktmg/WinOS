# Licenses

This is a working summary, not legal advice.

| Component | License | Source |
|---|---|---|
| WinOS source code | MIT | this repository |
| Winlator (rootfs build, glibc patch, ALSA plug-in, prefix template) | LGPL-2.1 | https://github.com/brunodev85/winlator |
| Vortek Vulkan bridge, from Winlator (`libwinosvk.so`, guest driver) | LGPL-2.1 | `third_party/vortek`, with our changes |
| Khronos Vulkan headers (build only) | Apache-2.0 OR MIT | https://github.com/KhronosGroup/Vulkan-Headers |
| Wine | LGPL-2.1-or-later | https://gitlab.winehq.org/wine/wine |
| glibc | LGPL-2.1-or-later | https://sourceware.org/glibc |
| Box64 | MIT | https://github.com/ptitSeb/box64 |
| Mesa (Turnip) | MIT | https://gitlab.freedesktop.org/mesa/mesa |
| Mesa 25.2.8 (libGL: llvmpipe, softpipe, Zink) | MIT | Ubuntu source `mesa=25.2.8-0ubuntu0.24.04.5`, `third_party/mesa`, `scripts/build-mesa.sh` |
| LLVM 18 (inside libGL) | Apache-2.0 with LLVM exceptions | https://github.com/llvm/llvm-project |
| Wine Mono 10.1.0 | several: LGPL, GPL, MIT, MS-PL, MPL-1.1, zlib, BSD; see `WineMono-COPYING.txt` | https://github.com/wine-mono/wine-mono/releases/tag/wine-mono-10.1.0 (binaries and `wine-mono-10.1.0-src.tar.xz`) |
| DXVK | zlib | https://github.com/doitsujin/dxvk |
| VKD3D | LGPL-2.1-or-later | https://gitlab.winehq.org/wine/vkd3d |
| GStreamer | LGPL-2.1-or-later | https://gitlab.freedesktop.org/gstreamer/gstreamer |
| FFmpeg libraries (GStreamer plug-in) | LGPL-2.1-or-later or GPL, depending on the build | https://ffmpeg.org |
| Fraunhofer FDK AAC | FDK AAC license; patents may apply | https://github.com/mstorsjo/fdk-aac |
| libmpeg2 | GPL-2.0 | https://code.videolan.org/videolan/libmpeg2 |
| Liberation fonts, Inter | OFL-1.1 | https://github.com/liberationfonts, https://github.com/rsms/inter |
| Fluent UI System Icons | MIT | https://github.com/microsoft/fluentui-system-icons |
| Rust crates | MIT, Apache-2.0, zlib or BSD | crates.io |

The license texts are in `third_party/licenses` and are packed into the APK under `assets/licenses`. The published source of the glibc changes and the ALSA plug-in is in `third_party/winlator`.

## Changes to third-party files

WinOS corrects one fault in the bundled `winealsa.so` (Wine 10.10, LGPL-2.1) on the device: requests for more than 32 sound channels are refused instead of overwriting memory. The change as source is `third_party/wine/winealsa-channel-limit.patch`, and the bytes are in `crates/winos-runtime/src/patches.rs`.

While unpacking, WinOS replaces the text `com.winlator` with `com.winosapp` inside runtime files. Apart from these two changes, no binary taken from Winlator is modified. The Vulkan bridge is built from Winlator source that we changed (`third_party/vortek`). The OpenGL library is our own build of Mesa with `third_party/mesa/winos-xlib-glx.patch`. From Wine Mono, build tools and reference assemblies are left out (`scripts/collect-mono.sh`).

## Before you publish WinOS

1. **Provide source.** LGPL and GPL components require offering the exact corresponding source with the binaries. `third_party/winlator` holds the glibc and ALSA changes, but the changes in Winlator's Wine build and its build scripts were not found in the Winlator repository. Ask the Winlator author for them or build these components yourself.
2. **Review the codecs.** libmpeg2 is GPL and FDK AAC has its own terms. Removing `libgstmpeg2dec.so`, `libmpeg2*` and `libfdk_aac.so` avoids both questions at the cost of some video formats.
3. **Check the name.** "WinOS" is close to Microsoft's trademark. Clear it with a lawyer before a public release.
4. **Do not add** Microsoft fonts or DLLs from Winlator's `rootfs_patches.tzst` and `wincomponents/`.
