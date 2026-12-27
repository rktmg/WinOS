# Compatibility

Results from phones: one so far. Results in emulation are in `TESTING.md`.

| Device | Android | GPU | WinOS | Program | Result | Notes |
|---|---|---|---|---|---|---|

## Graphics chips (0.5.0)

WinOS picks the graphics path from the driver it finds. **Only the Adreno path uses the graphics chip.**

| Chip | OpenGL | DirectX 9 to 11 | DirectX 12, Vulkan | Tested on this chip |
|---|---|---|---|---|
| Adreno 6xx, 7xx | Processor (llvmpipe). Zink on Turnip can be chosen, experimental | DXVK on Turnip | VKD3D, Turnip | No |
| Adreno, other generations | Processor | Processor | Not available | No |
| Mali | Processor | Processor | Not available | No. Version 0.1.1 ran an installer on a Mali-G52 |
| PowerVR | Processor | Processor | Not available | No |
| Samsung Xclipse | Processor | Processor | Not available | No |

Why there is no hardware path for Mali, PowerVR and Xclipse: Windows programs run against a GNU C Library system, which cannot load Android's graphics drivers. A bridge process written with the Android NDK is needed (Winlator uses VirGL and Vortek for this). WinOS does not have one yet. Turnip is a driver for Adreno only.

## Windows programs (0.5.0)

Checked by running them on an ARM64 Linux server and in emulation on an x86 computer, both without a graphics chip. Not checked on a phone.

| Kind | Result |
|---|---|
| 32-bit and 64-bit EXE programs | Run |
| .NET Framework 4 console and Windows Forms programs, 32-bit and 64-bit | Run with Wine Mono 10.1.0 |
| OpenGL through WGL | llvmpipe: OpenGL 4.5 in 64-bit programs, 4.3 in 32-bit programs |
| Direct3D 9 (32-bit and 64-bit), Direct3D 11 (64-bit) | Draw through WineD3D and llvmpipe |
| NSIS and MSI installers | Install their files |

- The first start of an environment registers .NET and takes longer. The first 3D frames can take several seconds while shaders are compiled.
- Wine Mono is not Microsoft .NET Framework: programs that need parts it lacks (much of WPF, for example) can fail.
- .NET 5 and newer are not included. Install Microsoft's .NET Desktop Runtime in the environment; this has not been tested.
- Visual C++ and other Microsoft runtimes are not included. WinOS names a missing DLL when it can.
- Programs with kernel drivers or anti-cheat do not run.

| Program | Where | WinOS | Result |
|---|---|---|---|
| NextStudio 0.06 installer | Xiaomi 2404ARN45A, Mali-G52, Android 16 | 0.1.1 | Installs the program |
| NextStudio 0.06 | same phone | 0.1.1 | Crashed at start (Wine sound driver, corrected in 0.1.2) |
| NextStudio 0.06 | Android 15 in a container on an ARM64 server, no 3D | 0.1.2 to 0.3.0 | Main window opens (sound stream checked with 0.1.2) |
