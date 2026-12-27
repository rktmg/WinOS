# Vortek Vulkan bridge

Source: Winlator (https://github.com/brunodev85/winlator), commit 21fb449, by brunodev85.
Licence: GNU LGPL 2.1, see `LICENSE`. The first commit that added this folder holds the files unchanged.

It lets Windows programs, which run in a glibc world, use the phone's own (bionic) Vulkan driver:
`server/` is loaded by the app as `libwinosvk.so`, `guest/` is the Vulkan driver the programs see.

Changes made by WinOS (see the Git history of this folder for the exact diffs):
- No Java or JNI: a UNIX socket server, a capability probe and C callbacks for window size and presenting.
- Frames are copied back to the CPU and given to the WinOS display server.
- Mapped memory falls back to dma-buf, AHardwareBuffer or imported host memory when a driver's
  opaque file descriptor cannot be mapped.
- Only device extensions and API versions the driver really has are enabled or reported.

`vulkan-headers/` are the Khronos Vulkan headers 1.3.302 (Apache-2.0 OR MIT).
`android-compat/` holds minimal declarations written for WinOS, to build without the Android NDK.
