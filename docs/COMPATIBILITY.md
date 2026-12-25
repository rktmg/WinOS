# Compatibility

Results from phones: one so far. Results in emulation are in `TESTING.md`.

| Device | Android | GPU | WinOS | Program | Result | Notes |
|---|---|---|---|---|---|---|

Expected limits: programs with kernel drivers or anti-cheat do not run. OpenGL programs do not run. 3D needs Adreno 6xx or 7xx. .NET Framework programs need Wine Mono.

| Program | Where | WinOS | Result |
|---|---|---|---|
| NextStudio 0.06 installer | Xiaomi 2404ARN45A, Mali-G52, Android 16 | 0.1.1 | Installs the program |
| NextStudio 0.06 | same phone | 0.1.1 | Crashed at start (Wine sound driver, corrected in 0.1.2) |
| NextStudio 0.06 | Android 15 in a container on an ARM64 server, no 3D | 0.1.2 to 0.3.0 | Main window opens (sound stream checked with 0.1.2) |
