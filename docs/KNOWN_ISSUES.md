# Known issues

1. **Little phone testing.** On a Xiaomi 2404ARN45A (Mali-G52, Android 16) setup works and the NextStudio 0.06 installer has run. Most tests run in Android 15 in a container, which has no SELinux, sound hardware or vendor battery rules.
2. **Hardware 3D without Adreno is unverified.** The bridge to the phone's Vulkan driver has only run against a software driver on a computer. On a phone it may show a black or wrong picture, or crash. Choose **Processor (OpenGL)** then.
3. **OpenGL is drawn by the processor** unless Zink is chosen. Zink has never run on a real graphics chip.
4. **3D frames are copied by the CPU.** Large screen sizes will cost speed. Winlator uses GPU buffers here.
5. **.NET:** Wine Mono covers .NET Framework partly. .NET 5 and newer need Microsoft's runtime, installed by hand.
6. **Windows are not Android windows.** Programs share one screen.
7. **Transparent and shaped windows** appear with a solid background.
8. **Coloured cursors** appear in black and white.
9. **DNS servers are fixed** to 8.8.8.8 and 8.8.4.4 in the runtime.
10. **No screen reader support** and English only.
11. **Title buttons of Windows programs** react slightly beside where they are drawn, so the right edge of Maximize closes the window. **Modern Window Appearance** corrects this. The small close button of tool windows also reacts up to 10 pixels to its left, with and without the setting. Two more things are the same with and without the setting: a quick drag of a window border can lose its last movement (5 of 24 drags in a test), and a minimized NextStudio does not come back with its Restore button, only with Maximize.
12. **A crash in WinOS ends the whole app**, including the Windows program. The reason is saved for the next report.
13. **Backups contain drive C: and the registry, not drive D:.** Imported files on drive D: need a copy of their own.
14. **A reset needs space for a second environment** (about 450 MB) while it works. Files that were saved inside a program's own folder are deleted with the program, also with **Keep my files**; the question before the reset says so.
15. **Copying from a 32-bit program** can fail now and then in the test on Linux, 2 of 24 times with 0.3.0 too. The cause is not known.
16. **Going back to 0.3.1 or older** resets the choices of Settings > Desktop. Programs and files stay.
17. **A controller** that is connected while a program starts was not found once in 17 runs of the test on ARM64 Linux. The cause is not known; the code for controllers did not change in 0.4.0.
