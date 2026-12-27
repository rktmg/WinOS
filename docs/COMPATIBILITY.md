# Compatibility

Results from phones: one so far. Results in emulation are in `TESTING.md`.

| Device | Android | GPU | WinOS | Program | Result | Notes |
|---|---|---|---|---|---|---|

## Graphics chips (0.6.0)

WinOS asks the phone's Vulkan driver what it can do and picks a path from the answer, not from the brand of the chip.

| Order | Used when | DirectX 9 to 11 | OpenGL | Verified on a phone |
|---|---|---|---|---|
| 1. Turnip | Adreno 6xx, 7xx | DXVK 2.4.1 (also DirectX 12 with VKD3D) | Processor; Zink can be chosen | No |
| 2. Bridge to the phone's driver | The driver offers Vulkan 1.1, a swapchain and is not a software renderer | DXVK 1.10.3 | Processor; Zink can be chosen only if the driver has null descriptors and timeline semaphores | **No** |
| 3. Processor | Everything else | WineD3D over llvmpipe | llvmpipe | Not applicable |

- **Mali (including G52 MC2), PowerVR, Samsung Xclipse:** path 2 if their driver passes the checks. Nobody has seen it work on any of them. A driver can pass the checks and still fail in a game.
- Many Mali drivers lack null descriptors. Zink is then not offered.
- DirectX 12 and Vulkan programs are not supported over the bridge.
- If 3D is broken on your phone, choose **Processor (OpenGL)** in Runtime > Direct3D.
- Runtime and the diagnostics report say which path is used. "Processor only" means no graphics chip.

The bridge is Winlator's Vortek (LGPL-2.1), see `third_party/vortek`. VirGL (OpenGL over OpenGL ES) is not included.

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
- .NET 5 and newer are not included. A program published "self-contained" brings its own runtime; in GitHub Actions a small x64 one for each of .NET 5 to 8 started (`scripts/test-dotnet.sh`). Real applications have not been tried. Installing Microsoft's .NET Desktop Runtime has not been tested.
- Microsoft's Visual C++ Redistributables are not included. Wine has its own versions of the common DLLs (`msvcp140`, `vcruntime140`); no program built with Visual C++ has been tested. WinOS names a missing DLL when it can.
- Programs with kernel drivers or anti-cheat do not run.

| Program | Where | WinOS | Result |
|---|---|---|---|
| NextStudio 0.06 installer | Xiaomi 2404ARN45A, Mali-G52, Android 16 | 0.1.1 | Installs the program |
| NextStudio 0.06 | same phone | 0.1.1 | Crashed at start (Wine sound driver, corrected in 0.1.2) |
| NextStudio 0.06 | Android 15 in a container on an ARM64 server, no 3D | 0.1.2 to 0.3.0 | Main window opens (sound stream checked with 0.1.2) |
