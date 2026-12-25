# Changelog

## 0.1.1 (25 December 2026)

- Fixed: when a program could not start, WinOS hid the reason. Wine's error output was switched off and the message only mentioned 3D games. Errors are now always recorded, and the message names the cause: a missing DLL, OpenGL, Direct3D without a supported chip, .NET, a crash, or the signal with which Android stopped Box64.
- Fixed: setup reported success after copying files. It now opens a real Windows program and fails with the reason if no window appears.
- Diagnostics: **Set up now** or **Test Windows support** button. The report contains the result of the start test.
- Tests run in real Android 15 on ARM64, with the system calls limited to what Android 16 allows for apps.
- Updating keeps environments, programs, files and settings.

## 0.1.0 (25 December 2026)

First build: runtime installation, environments, library, installers, display server, sound bridge, controllers, touch controls, backups, diagnostics and the complete interface. The build is reproducible, and all license texts are inside the APK.
