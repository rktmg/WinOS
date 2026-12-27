# WinOS 0.6.0

Experimental hardware 3D on phones without Adreno. **Not tested on a phone. It is not verified that any graphics chip is used on Mali, PowerVR or Xclipse.**

- Direct3D 9 to 11 can use the phone's own Vulkan driver, if it passes WinOS's checks
- Zink OpenGL works now (it could not start in 0.5.0); it is off unless you choose it
- If a picture is black or wrong: Runtime > Direct3D > Processor (OpenGL)

Install it over 0.5.0. Programs and files stay. Do not uninstall the earlier version.

Needs a 64-bit ARM phone, Android 8 or newer and about 1.5 GB of free storage. Signed with the development key of the earlier versions.

The APK is larger than GitHub allows for a file in a repository, so it is not in `release/`.

Limits: `docs/COMPATIBILITY.md` and `docs/KNOWN_ISSUES.md`.
