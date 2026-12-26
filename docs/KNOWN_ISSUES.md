# Known issues

1. **Little phone testing.** On a Xiaomi 2404ARN45A (Mali-G52, Android 16) setup works and the NextStudio 0.06 installer has run. Most tests run in Android 15 in a container, which has no SELinux, sound hardware or vendor battery rules.
2. **3D only on Adreno.** Mali, PowerVR and Xclipse phones have no 3D path.
3. **No OpenGL.** The display server has no GLX.
4. **3D frames are copied by the CPU.** Large screen sizes will cost speed. Winlator uses GPU buffers here.
5. **.NET** programs need Wine Mono, which is not included.
6. **Windows are not Android windows.** Programs share one screen.
7. **Transparent and shaped windows** appear with a solid background.
8. **Coloured cursors** appear in black and white.
9. **DNS servers are fixed** to 8.8.8.8 and 8.8.4.4 in the runtime.
10. **No screen reader support** and English only.
11. **Title buttons of Windows programs** react slightly beside where they are drawn, so the right edge of Maximize closes the window. **Modern Window Appearance** corrects this. The small close button of tool windows also reacts up to 10 pixels to its left, with and without the setting. Two more things are the same with and without the setting: a quick drag of a window border can lose its last movement (5 of 24 drags in a test), and a minimized NextStudio does not come back with its Restore button, only with Maximize.
12. **A crash in WinOS ends the whole app**, including the Windows program. The reason is saved for the next report.
13. **Backups contain drive C: and the registry, not drive D:.** Imported files on drive D: need a copy of their own.
14. **A reset needs space for a second environment** (about 450 MB) while it works. Files that were saved inside a program's own folder are deleted with the program, also with **Keep my files**; the question before the reset says so.
15. **Home screen shortcuts close WinOS.** A shortcut starts its program, but WinOS takes it for finished in the same moment (`finish_session` in `app.rs`), and Android then ends WinOS (`ForegroundServiceDidNotStartInTimeException`). Seen on Android 15 in the container; the code is the same since 0.1.2. Opening the program inside WinOS works. Not part of stage 1 and not corrected yet.
