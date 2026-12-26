# Third-party material

- `licenses/`: license texts of everything WinOS ships. They are also packed into the APK under `assets/licenses/`. The texts in `system-libraries/` come from the Ubuntu packages of the same libraries.
- `winlator/`: source of the glibc changes and the ALSA plug-in that are part of the bundled runtime. Unmodified copy from `brunodev85/winlator` at commit `21fb449e9792825dfbaa220c307c0da7f18d074d`, LGPL-2.1.

See `docs/LICENSES.md` for the open points about corresponding source.

`mesa/` holds our change to Mesa's Xlib GLX (MIT).

`wine/` holds our correction to Wine 10.10 as a source patch (LGPL-2.1, like Wine).
