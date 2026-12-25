package com.winosapp;

import android.view.Surface;

/** Functions implemented in Rust (crates/winos-android/src/jni.rs). */
final class Native {
    static { System.loadLibrary("winos"); }
    private Native() {}

    static final int BACK = 0, PAUSE = 1, RESUME = 2, DARK = 3, INSETS = 4, KEYBOARD = 5, BACKSPACE = 6, ENTER = 7, CLOSE_SESSION = 8;
    static final int GPU = 0, CLIPBOARD = 1, LAUNCH = 2, PHONE = 3;

    static native String init(String files, String apk, String model, String android, String phone, int utcOffset);
    static native void surface(int which, Surface s, int w, int h, float scale);
    static native void touch(int phase, int finger, float x, float y, long ms);
    static native void text(String s);
    static native void key(int code, boolean down, int ch);
    static native void mouse(int kind, float x, float y);
    static native void event(int what, float a, float b, float c, float d);
    static native void pad(int slot, String name, int buttons, float[] axes);
    static native void picked(int kind, String arg, String name, int fd);
    static native void info(int what, String s);
    static native String next();
}
