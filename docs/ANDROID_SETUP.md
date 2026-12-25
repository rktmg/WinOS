# Android notes

## Install

`adb install WinOS.apk`, or open the file on the phone and allow installing from that source. Google Play Protect may warn that the app targets an older Android version. This is expected, see below. Google Play does not accept this target version.

## Why target SDK 28

From target SDK 29, Android refuses to run programs from an app's private storage. Wine and Box64 are unpacked there. `minSdkVersion` is 26 because of AAudio and shared memory.

## Permissions

| Permission | Use |
|---|---|
| Internet | Windows programs that use the network, local controller messages |
| Storage | Asked only when you tap Allow in Files, for drive E: |
| Foreground service | Keeps an open Windows app alive |
| Vibrate | Controller rumble |

## Limits set by Android

- WinOS works only in the main user profile. The runtime path `/data/data/com.winosapp` is compiled in.
- Android 12 and newer may stop apps that have more than 32 child processes. If Windows apps close by themselves, turn on **Disable child process restrictions** in Developer options, where available.
- Phones that use 16 KB memory pages cannot run the included Wine.
- Leaving WinOS pauses the open Windows app. It continues when you return.
