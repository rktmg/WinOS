package com.winosapp;

import android.app.Activity;
import android.app.Notification;
import android.app.NotificationManager;
import android.content.Context;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.drawable.Icon;
import android.view.View;
import android.view.WindowManager;

/** Calls to Android 8 APIs that are missing from the API 23 compile library. */
final class Compat {
    static final int IMMUTABLE = 0x04000000;
    private Compat() {}

    static void channel(NotificationManager m, Notification.Builder b, String id, String name) {
        try {
            Class<?> c = Class.forName("android.app.NotificationChannel");
            Object ch = c.getConstructor(String.class, CharSequence.class, int.class).newInstance(id, name, 2);
            NotificationManager.class.getMethod("createNotificationChannel", c).invoke(m, ch);
            Notification.Builder.class.getMethod("setChannelId", String.class).invoke(b, id);
        } catch (ReflectiveOperationException e) {
            android.util.Log.e("WinOS", "notification channel", e);
        }
    }
    static void startForeground(Context c, Intent i) {
        try {
            Context.class.getMethod("startForegroundService", Intent.class).invoke(c, i);
        } catch (ReflectiveOperationException e) {
            android.util.Log.e("WinOS", "foreground service", e);
        }
    }
    /** Offers a home screen shortcut. Returns false when the launcher does not support it. */
    static boolean pin(Context c, String id, String label, Bitmap icon, Intent open) {
        try {
            Class<?> info = Class.forName("android.content.pm.ShortcutInfo");
            Class<?> builder = Class.forName("android.content.pm.ShortcutInfo$Builder");
            Class<?> manager = Class.forName("android.content.pm.ShortcutManager");
            Object b = builder.getConstructor(Context.class, String.class).newInstance(c, id);
            builder.getMethod("setShortLabel", CharSequence.class).invoke(b, label);
            builder.getMethod("setIcon", Icon.class).invoke(b, Icon.createWithBitmap(icon));
            builder.getMethod("setIntent", Intent.class).invoke(b, open);
            Object m = c.getSystemService("shortcut");
            if (!(Boolean) manager.getMethod("isRequestPinShortcutSupported").invoke(m)) return false;
            Object s = builder.getMethod("build").invoke(b);
            return (Boolean) manager.getMethod("requestPinShortcut", info, android.content.IntentSender.class).invoke(m, s, null);
        } catch (ReflectiveOperationException e) {
            android.util.Log.e("WinOS", "shortcut", e);
            return false;
        }
    }
    static void capturePointer(View v, boolean on) {
        try {
            View.class.getMethod(on ? "requestPointerCapture" : "releasePointerCapture").invoke(v);
        } catch (ReflectiveOperationException e) {
            android.util.Log.e("WinOS", "pointer capture", e);
        }
    }
    /** Draws behind the camera cutout on Android 9 and newer. */
    static void useCutout(Activity a) {
        try {
            WindowManager.LayoutParams p = a.getWindow().getAttributes();
            p.getClass().getField("layoutInDisplayCutoutMode").setInt(p, 1);
            a.getWindow().setAttributes(p);
        } catch (ReflectiveOperationException e) {
            // Android 8 has no cutout setting.
        }
    }
}
