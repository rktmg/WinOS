# WinOS 0.5.0

.NET Framework programs, OpenGL and 3D on phones without Adreno. **Not tested on a phone.**

- Wine Mono 10.1.0 is included and set up automatically
- OpenGL works, drawn by the processor
- DirectX 9 to 11 work on any chip. Without Adreno the processor draws them, which is too slow for most games
- DirectX 12, Vulkan and hardware 3D still need Qualcomm Adreno 6xx or 7xx

Install it over 0.4.0, then tap **Set up now** once. Programs and files stay. Do not uninstall the earlier version.

Needs a 64-bit ARM phone, Android 8 or newer and about 1.5 GB of free storage. Signed with the development key of the earlier versions.

The APK is larger than GitHub allows for a file in a repository, so it is not in `release/`.

Limits: `docs/COMPATIBILITY.md` and `docs/KNOWN_ISSUES.md`.
