# Architecture

```
Java bridge ── events ──▶ winos-android ──▶ winos-ui ──▶ winos-runtime::Service ──▶ winos-core
     ▲                        │  ▲                               │
     └────── commands ────────┘  └── frames ── winos-xserver ◀───┴── box64 ▸ wine ▸ program.exe
```

- **The interface never touches the runtime directly.** It reads `Snapshot`s and calls `Service`. Slow work is a job on its own thread with progress and cancel; one job runs at a time.
- **State** is one JSON file, written to a temporary file, synced and swapped. The previous version is kept and used when the file is damaged.
- **Errors** are typed (`winos_core::Error`) and carry a sentence for the user.
- **Unsafe code** is limited to socket descriptors, memory mappings, JNI, native windows and AAudio, each behind a safe type.

## Interface

`winos-ui` is an immediate-mode toolkit on a software canvas. The same code runs on a phone and in `winos-dev`, so screens can be rendered and driven without a device. Colours, radii and type sizes come from one `Palette` and a few constants in `ui.rs`. A frame is drawn only after input, a state change or during animation. `desktop.rs` draws the wallpaper, icons, Dashboard, taskbar and Start menu; `windows.rs` holds the open windows and their places, `personalize.rs` the menus and settings of the desktop, and `screens.rs` draws what is inside a window. The choices are in `Desktop` in `model.rs`. `audit.rs` taps every control and compares the effects with `docs/ui-inventory.txt`.

## Display

`winos-xserver` runs on one thread that owns all state. Each window has its own surface. Damage is collected and composed at most 60 times per second. The guest picture and the interface are separate Android surfaces: the lower one has the guest's resolution and is scaled by the display hardware, the upper one is transparent.

Windows programs run inside Wine's virtual desktop. WinOS hides the desktop itself, so programs appear directly on the WinOS background. They are not separate Android windows. The Windows button in the session bar switches between them.

## Runtime path

Runtime binaries contain the package id. `archive::relocate` replaces it while unpacking. This works only because `com.winosapp` and `com.winlator` have the same length, which is checked at compile time. A different package id must also have 12 characters.

## Window appearance

Wine draws title bars itself, from the colours and sizes in the user registry. `window_look.rs` changes six of them while no Windows program runs. It writes a record of the exact earlier values first, then the registry. Turning it off restores a value only while it is still the one from WinOS, removes values that did not exist, and deletes the record last, so every step can be repeated after an interruption.

## Threads

| Thread | Work |
|---|---|
| Android main | Events, platform requests |
| `winos-commands` (Java) | Waits for requests from Rust |
| `winos-ui` | Interface state and drawing |
| `winos-guest` | Copies the guest screen |
| `winos-x`, `winos-shm`, `winos-audio`, `winos-gamepad` | Servers for the guest |
| `winos-watch`, `winos-job`, `winos-log` | Session, jobs, log |
