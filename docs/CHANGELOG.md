# Changelog

## 0.6.0 (27 December 2026, not tested on a phone)

- **Hardware 3D beyond Adreno (experimental, unverified):** WinOS can now use the phone's own Vulkan driver through a bridge (Winlator's Vortek, LGPL-2.1). It is chosen from what the driver reports. **Nothing shows yet that it works on Mali or any other real chip.**
- **Zink OpenGL could never start in 0.5.0:** the bundled library was built without it and did not show its frames. Both are fixed; the library is replaced at the next program start.
- The processor is still the fallback, and software Vulkan is never called hardware acceleration.

## 0.5.0 (27 December 2026, not tested on a phone)

- **.NET Framework programs** run with Wine Mono 10.1.0, which is now included. Each environment is set up for it at its next start. .NET 5 and newer are recognized and explained.
- **OpenGL** works, drawn by the processor with Mesa 25.2.8 llvmpipe. Devices with a Vulkan driver can choose Zink (experimental, untested).
- **Direct3D 9 to 11 without Adreno** now works through WineD3D and llvmpipe instead of being off. It is slow. Hardware 3D is still Adreno only.
- After updating, **Set up** has to be run once more. Programs, environments and files stay.
- The app grows by about 52 MB and needs about 300 MB more storage.

## 0.4.0 (26 December 2026, not tested on a phone, not published)

- **The desktop adapts to the display.** Icons, Dashboard and taskbar each have their own area, one below the other on an upright phone and side by side on a phone on its side. They never overlap. What does not fit can be scrolled.
- **Dashboard:** hide, collapse or move it, and switch each section on its own. The introduction appears only while the library is empty and stays away once it is closed.
- **Shortcuts:** hold an icon to open, pin, rename, hide or remove it or to see its properties; hold and drag to move it. Removing or hiding a shortcut never touches the program. Settings > Desktop brings everything back.
- **Taskbar:** icons only, or icons with names, in three sizes. Programs can be pinned. Open and active windows are marked. What does not fit is in a **More** menu, and holding a button shows its full name.
- **Windows:** several can be open at once, also on a phone. On a phone on its side and on tablets they can be moved, and sized down to 340 x 200 dp. A maximized window reaches the edges beside the camera, so the wallpaper no longer shows there. Each window remembers a place for upright and one for sideways.
- **Turning the phone** keeps windows, pages, search text and choices.
- **Soft keyboard:** the Start menu, dialogs and fields stay above it, also on a phone on its side.
- New category **Settings > Desktop** with Icons, Dashboard, Taskbar and Layout. Everything there is saved in `winos.json`; files of earlier versions are read as before.
- Wine, Box64, setup, start, graphics and sound are unchanged.

## 0.3.1 (26 December 2026, not tested on a phone, not published)

- **Home screen shortcuts** no longer close WinOS. WinOS took the program that a shortcut had just started for finished, since 0.1.2 or earlier.
- **Backups** now contain sparse files, files over 1 GB, empty folders, permissions and links inside the environment. Every backup has a list with sizes and SHA-256 checksums and is read back completely before it is called saved. Before, sparse files were lost without a message and large backups could not be restored. A file that cannot be read stops the backup. Links that lead outside the environment are not saved, and WinOS says which.
- **Restoring** checks the whole file and the free space first and always adds a new environment. A damaged, incomplete or cancelled restore changes nothing. Backups of 0.3.0 and earlier still work, but have no checksums to check.
- **Reset** offers **Keep my files** and **Erase everything**, and lists what is deleted and what stays. Erasing needs a second switch. The new environment is complete before the old one goes. An interrupted reset is undone or completed at the next start.
- **Cancel** works during backup, restore, reset and the creation of an environment, and stops Windows setup while files are unpacked. At the last step of a task it is switched off. Deleting an environment and exporting the registry cannot be cancelled.
- A long list in the question before a reset no longer pushes its buttons under Android's navigation bar.

## 0.3.0-modern-test (26 December 2026, experiment, not a release)

- New setting **Modern Window Appearance** (Settings > Appearance), off by default. It gives Windows programs light title bars and wider title buttons.
- It changes six values in the user registry of each environment: five title bar colours and `CaptionWidth`. Wine, its theme, Box64 and the way programs start are unchanged. Values that somebody had changed are left alone.
- The earlier values are kept in `window-look.json` beside the prefix and put back when the setting is turned off.
- With the setting on, title buttons react exactly where they are drawn. With it off, the look and behaviour of 0.3.0 stay, including this fault: 5 of the 16 pixel columns of Maximize close the window, and 7 of Minimize maximize it.

## 0.3.0 (26 December 2026)

- WinOS is now a desktop: wallpaper, icons, and a taskbar with Start, Search and a clock. The wallpaper is drawn by WinOS, with a day and a night version.
- Every section opens in a window with minimize, maximize and close. On a tablet, windows can be moved and the desktop behind them can be used.
- Start menu with search, pinned programs and sections, and the programs used last. The clock opens a panel with recent events and the state of the system.
- The **More** panel and the side bar are gone; the Start menu and the taskbar lead to the same places. All 1,711 recorded actions of 0.1.2 still exist.
- The layout follows the look of a desktop system in general. It contains no Microsoft logos, wallpapers or fonts, and no code or images from other projects.
- Wine, Box64, setup, start, graphics, sound and the data format are unchanged.

## 0.2.0 (25 December 2026)

- New look for every screen, dialog, menu and status view, with rounded cards, a translucent taskbar, short animations and new light and dark colours. Own artwork, Inter font and Fluent UI System Icons; no Microsoft logos or fonts.
- Home: search over programs, settings and Windows tools, the program used last, installed programs, state of Windows support, shortcuts to Runtime and Diagnostics.
- Programs have a menu with Open, Details, Rename, Add to home screen, Change icon and Remove. A program whose file is gone shows **File missing** in every list.
- Settings on a phone are a list of categories. Wide displays show the list and the category side by side.
- Drawing takes about half the time of 0.1.2, measured on a computer. The blur switches itself off when a device is too slow for it.
- Fixed: text cut off by a scrolling area could close the app at some display densities.
- Nothing was removed. A test compares the interface with the 1,711 actions recorded from 0.1.2 (`docs/ui-inventory.txt`). Wine, Box64, setup, start, graphics, sound and the data format are unchanged.

## 0.1.2 (25 December 2026)

- Fixed: programs that ask for more than 32 sound channels crashed at start. This is a fault in Wine 10.10's ALSA driver and affects programs made with JUCE. Found with NextStudio 0.06, which now opens on a device without 3D. An existing installation is corrected at the next start of a program.
- Fixed: 0.1.1 blamed missing 3D graphics for this crash. A crash is now called a crash, and graphics libraries are mentioned only as a possibility.

## 0.1.1 (25 December 2026)

- Fixed: when a program could not start, WinOS hid the reason. Wine's error output was switched off and the message only mentioned 3D games. Errors are now always recorded, and the message names the cause: a missing DLL, OpenGL, Direct3D without a supported chip, .NET, a crash, or the signal with which Android stopped Box64.
- Fixed: setup reported success after copying files. It now opens a real Windows program and fails with the reason if no window appears.
- Diagnostics: **Set up now** or **Test Windows support** button. The report contains the result of the start test.
- Tests run in real Android 15 on ARM64, with the system calls limited to what Android 16 allows for apps.
- Updating keeps environments, programs, files and settings.

## 0.1.0 (25 December 2026)

First build: runtime installation, environments, library, installers, display server, sound bridge, controllers, touch controls, backups, diagnostics and the complete interface. The build is reproducible, and all license texts are inside the APK.
