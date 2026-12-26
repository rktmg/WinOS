package com.winosapp;

import android.Manifest;
import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Intent;
import android.content.pm.ActivityInfo;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.database.Cursor;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.net.Uri;
import android.opengl.EGL14;
import android.opengl.EGLConfig;
import android.opengl.EGLContext;
import android.opengl.EGLDisplay;
import android.opengl.EGLSurface;
import android.opengl.GLES20;
import android.os.Build;
import android.os.Bundle;
import android.os.Environment;
import android.os.ParcelFileDescriptor;
import android.os.Vibrator;
import android.provider.OpenableColumns;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.view.inputmethod.InputMethodManager;
import android.widget.FrameLayout;
import android.widget.TextView;
import android.widget.Toast;
import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.TimeZone;

/** Hosts the two surfaces and carries out platform requests. All screens are drawn by Rust. */
public class MainActivity extends Activity {
    private static final int PICK = 10, SAVE = 20, STORAGE = 30;
    /** The single visible activity; the command thread outlives rotations and restarts. */
    private static volatile MainActivity current;
    private static boolean pumping;

    private Screen screen;
    private SurfaceView guest;
    private String pickArg = "", saveFrom;
    private boolean landscape, darkBars, darkTop, ready, capture;

    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        if (state != null) { pickArg = state.getString("pickArg", ""); saveFrom = state.getString("saveFrom"); }
        Compat.useCutout(this);
        String error = start();
        if (error != null) {
            TextView t = new TextView(this);
            t.setPadding(60, 160, 60, 60);
            t.setTextSize(17);
            t.setTextColor(0xFFFFFFFF);
            t.setBackgroundColor(0xFF202020);
            t.setText("WinOS could not start.\n\n" + error);
            setContentView(t);
            return;
        }
        ready = true;
        FrameLayout root = new FrameLayout(this) {
            @Override public WindowInsets onApplyWindowInsets(WindowInsets i) { insets(i); return i.consumeSystemWindowInsets(); }
        };
        guest = new SurfaceView(this);
        guest.getHolder().addCallback(new SurfaceHolder.Callback() {
            @Override public void surfaceCreated(SurfaceHolder h) {}
            @Override public void surfaceChanged(SurfaceHolder h, int f, int w, int he) { Native.surface(1, h.getSurface(), w, he, 1); }
            @Override public void surfaceDestroyed(SurfaceHolder h) { Native.surface(1, null, 0, 0, 1); }
        });
        guest.setVisibility(View.GONE);
        root.addView(guest, new FrameLayout.LayoutParams(1, 1, Gravity.TOP | Gravity.LEFT));
        screen = new Screen(this);
        root.addView(screen, new FrameLayout.LayoutParams(-1, -1));
        setContentView(root);
        screen.requestFocus();
        bars();
        current = this;
        pump();
        probeGpu();
        dark(getResources().getConfiguration());
        if (state == null) shortcut(getIntent());
    }
    private String start() {
        boolean arm = false;
        for (String abi : Build.SUPPORTED_64_BIT_ABIS) arm |= abi.equals("arm64-v8a");
        if (!arm) return "This phone does not have a 64-bit ARM processor.";
        // The runtime has this exact path compiled in.
        String files = "/data/data/" + getPackageName() + "/files";
        getFilesDir();
        if (!new File(files).canWrite()) return "WinOS works only in the main user profile, not in a work profile, second user or cloned app.";
        try {
            int offset = TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 1000;
            return Native.init(files, getPackageCodePath(), Build.MANUFACTURER + " " + Build.MODEL, Build.VERSION.RELEASE, phone(), offset);
        } catch (UnsatisfiedLinkError e) {
            return e.getMessage();
        }
    }
    private String phone() {
        boolean ok = checkSelfPermission(Manifest.permission.WRITE_EXTERNAL_STORAGE) == PackageManager.PERMISSION_GRANTED;
        return ok ? Environment.getExternalStorageDirectory().getPath() : "";
    }
    @Override protected void onSaveInstanceState(Bundle b) {
        super.onSaveInstanceState(b);
        b.putString("pickArg", pickArg);
        b.putString("saveFrom", saveFrom);
    }
    @Override protected void onNewIntent(Intent i) { super.onNewIntent(i); shortcut(i); }
    private void shortcut(Intent i) {
        String id = i == null ? null : i.getStringExtra("app");
        if (ready && id != null) Native.info(Native.LAUNCH, id);
    }
    @Override protected void onResume() {
        super.onResume();
        if (!ready) return;
        current = this;
        bars();
        Native.info(Native.PHONE, phone());
        Native.event(Native.RESUME, 0, 0, 0, 0);
    }
    @Override protected void onPause() {
        if (ready) Native.event(Native.PAUSE, 0, 0, 0, 0);
        super.onPause();
    }
    @Override protected void onDestroy() {
        if (current == this) current = null;
        super.onDestroy();
    }
    @Override public void onConfigurationChanged(Configuration c) { super.onConfigurationChanged(c); dark(c); }
    private void dark(Configuration c) {
        if (ready) Native.event(Native.DARK, (c.uiMode & Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES ? 1 : 0, 0, 0, 0);
    }
    @Override public void onWindowFocusChanged(boolean focus) {
        super.onWindowFocusChanged(focus);
        if (!focus || !ready) return;
        bars();
        // The system drops the lock whenever the window loses focus.
        if (capture) Compat.capturePointer(screen, true);
        ClipData d = clipboard().getPrimaryClip();
        if (landscape && d != null && d.getItemCount() > 0 && d.getItemAt(0).getText() != null) Native.info(Native.CLIPBOARD, d.getItemAt(0).getText().toString());
    }
    @Override public boolean dispatchKeyEvent(KeyEvent e) { return ready && screen.key(e) || super.dispatchKeyEvent(e); }

    private void insets(WindowInsets i) {
        float k = getResources().getDisplayMetrics().density;
        int bottom = i.getSystemWindowInsetBottom();
        boolean kb = bottom > 140 * k;
        Native.event(Native.INSETS, landscape ? 0 : i.getSystemWindowInsetTop() / k, landscape ? 0 : i.getSystemWindowInsetRight() / k, kb || landscape ? 0 : bottom / k, landscape ? 0 : i.getSystemWindowInsetLeft() / k);
        Native.event(Native.KEYBOARD, kb ? bottom / k : 0, 0, 0, 0);
    }
    private void bars() {
        int f = View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION;
        if (landscape) f |= View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY;
        else {
            if (!darkTop) f |= View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR;
            if (!darkBars) f |= 0x10; // Dark navigation icons, Android 8.
        }
        getWindow().getDecorView().setSystemUiVisibility(f);
    }
    private ClipboardManager clipboard() { return (ClipboardManager) getSystemService(CLIPBOARD_SERVICE); }

    /** Waits for requests from Rust on its own thread. */
    private static synchronized void pump() {
        if (pumping) return;
        pumping = true;
        Thread t = new Thread("winos-commands") {
            @Override public void run() {
                for (;;) {
                    final String c = Native.next();
                    if (c == null) return;
                    // While the activity is being recreated, requests wait for the new one.
                    MainActivity a;
                    while ((a = current) == null) { try { sleep(50); } catch (InterruptedException e) { return; } }
                    final MainActivity to = a;
                    a.runOnUiThread(new Runnable() { @Override public void run() { to.command(c.split("\u001f", -1)); } });
                }
            }
        };
        t.setDaemon(true);
        t.start();
    }
    private void command(String[] c) {
        String v = c.length > 1 ? c[1] : "";
        boolean on = v.equals("1");
        switch (c[0]) {
            case "guest": guest(Integer.parseInt(v), Integer.parseInt(c[2]), Integer.parseInt(c[3]), Integer.parseInt(c[4])); break;
            case "pick": pick(Integer.parseInt(v), c[2]); break;
            case "save": save(v); break;
            case "keyboard": keyboard(on); break;
            case "awake":
                if (on) getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
                else getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
                break;
            case "landscape":
                landscape = on;
                setRequestedOrientation(on ? ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE : ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED);
                bars();
                screen.requestApplyInsets();
                break;
            case "capture": capture = on; Compat.capturePointer(screen, on); break;
            case "bars": darkBars = on; darkTop = c[2].equals("1"); bars(); break;
            case "foreground":
                Intent s = new Intent(this, SessionService.class).putExtra("title", v);
                if (v.isEmpty()) stopService(s); else Compat.startForeground(this, s);
                break;
            case "copy": clipboard().setPrimaryClip(ClipData.newPlainText("WinOS", v)); break;
            case "share": open(Intent.createChooser(new Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_SUBJECT, "WinOS report").putExtra(Intent.EXTRA_TEXT, v), null), 0); break;
            case "shortcut": pin(v, c[2]); break;
            case "storage": requestPermissions(new String[]{Manifest.permission.READ_EXTERNAL_STORAGE, Manifest.permission.WRITE_EXTERNAL_STORAGE}, STORAGE); break;
            case "rumble": ((Vibrator) getSystemService(VIBRATOR_SERVICE)).vibrate(Math.max(1, Integer.parseInt(v))); break;
            case "leave": moveTaskToBack(true); break;
            default: android.util.Log.w("WinOS", "unknown command " + c[0]);
        }
    }
    private void guest(int x, int y, int w, int h) {
        boolean show = w > 0 && h > 0;
        screen.playing = show;
        if (show) {
            FrameLayout.LayoutParams p = new FrameLayout.LayoutParams(w, h, Gravity.TOP | Gravity.LEFT);
            p.leftMargin = x;
            p.topMargin = y;
            guest.setLayoutParams(p);
        }
        guest.setVisibility(show ? View.VISIBLE : View.GONE);
    }
    private void keyboard(boolean on) {
        InputMethodManager m = (InputMethodManager) getSystemService(INPUT_METHOD_SERVICE);
        screen.requestFocus();
        if (on) m.showSoftInput(screen, 0); else m.hideSoftInputFromWindow(screen.getWindowToken(), 0);
    }
    private void open(Intent i, int code) {
        try {
            if (code == 0) startActivity(i); else startActivityForResult(i, code);
        } catch (ActivityNotFoundException e) {
            toast("No app can do this on your phone");
        }
    }
    private void toast(String s) { Toast.makeText(this, s, Toast.LENGTH_LONG).show(); }
    private void pick(int kind, String arg) {
        pickArg = arg;
        open(new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType(kind == 1 ? "image/*" : "*/*"), PICK + kind);
    }
    private void save(String path) {
        saveFrom = path;
        open(new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("application/octet-stream").putExtra(Intent.EXTRA_TITLE, new File(path).getName()), SAVE);
    }
    @Override protected void onActivityResult(int code, int result, Intent data) {
        if (result != RESULT_OK || data == null || data.getData() == null) return;
        final Uri u = data.getData();
        if (code == SAVE && saveFrom != null) {
            final String from = saveFrom;
            saveFrom = null;
            new Thread("winos-save") { @Override public void run() { copyOut(from, u); } }.start();
        } else if (code >= PICK && code < PICK + 4) {
            try {
                ParcelFileDescriptor p = getContentResolver().openFileDescriptor(u, "r");
                if (p != null) Native.picked(code - PICK, pickArg, name(u), p.detachFd());
            } catch (IOException | SecurityException e) {
                toast("This file could not be opened");
            }
        }
    }
    private void copyOut(String from, Uri to) {
        boolean ok = false;
        try (InputStream in = new FileInputStream(from); OutputStream out = getContentResolver().openOutputStream(to, "wt")) { // "w" alone may keep the end of a longer file
            byte[] b = new byte[1 << 17];
            for (int n; (n = in.read(b)) > 0; ) out.write(b, 0, n);
            ok = true;
        } catch (IOException | SecurityException e) {
            android.util.Log.e("WinOS", "save", e);
        }
        final String m = ok ? "Saved" : "The file could not be saved";
        runOnUiThread(new Runnable() { @Override public void run() { toast(m); } });
    }
    private String name(Uri u) {
        try (Cursor c = getContentResolver().query(u, new String[]{OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (c != null && c.moveToFirst() && c.getString(0) != null) return c.getString(0);
        }
        String s = u.getLastPathSegment();
        return s == null ? "file" : s;
    }
    private void pin(String id, String label) {
        Bitmap icon = null;
        File f = new File(getFilesDir(), "icons/" + id);
        if (f.isFile()) icon = decodeIcon(f);
        if (icon == null) icon = BitmapFactory.decodeResource(getResources(), R.drawable.ic_shortcut);
        Intent open = new Intent(this, MainActivity.class).setAction(Intent.ACTION_VIEW).putExtra("app", id).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        if (!Compat.pin(this, id, label, icon, open)) toast("Your home screen does not support shortcuts");
    }
    /** Icons are stored as PNG, or as width, height and RGBA bytes. */
    private static Bitmap decodeIcon(File f) {
        Bitmap b = BitmapFactory.decodeFile(f.getPath());
        if (b != null) return b;
        try (java.io.DataInputStream in = new java.io.DataInputStream(new FileInputStream(f))) {
            int w = Integer.reverseBytes(in.readInt()), h = Integer.reverseBytes(in.readInt());
            if (w < 1 || h < 1 || w > 512 || h > 512) return null;
            byte[] p = new byte[w * h * 4];
            in.readFully(p);
            int[] argb = new int[w * h];
            for (int i = 0; i < argb.length; i++) argb[i] = (p[i * 4 + 3] & 255) << 24 | (p[i * 4] & 255) << 16 | (p[i * 4 + 1] & 255) << 8 | p[i * 4 + 2] & 255;
            return Bitmap.createScaledBitmap(Bitmap.createBitmap(argb, w, h, Bitmap.Config.ARGB_8888), 192, 192, true);
        } catch (IOException e) {
            return null;
        }
    }
    @Override public void onRequestPermissionsResult(int code, String[] p, int[] r) {
        if (code == STORAGE) {
            Native.info(Native.PHONE, phone());
            if (phone().isEmpty()) toast("Storage access was not allowed. You can still import single files.");
        }
    }
    /** Asks the graphics driver for its name; the kernel's own file is hidden on many phones. */
    private static void probeGpu() {
        new Thread("winos-gpu") {
            @Override public void run() {
                EGLDisplay d = EGL14.eglGetDisplay(EGL14.EGL_DEFAULT_DISPLAY);
                int[] v = new int[2], n = new int[1];
                if (!EGL14.eglInitialize(d, v, 0, v, 1)) return;
                EGLConfig[] c = new EGLConfig[1];
                int[] want = {EGL14.EGL_RENDERABLE_TYPE, EGL14.EGL_OPENGL_ES2_BIT, EGL14.EGL_SURFACE_TYPE, EGL14.EGL_PBUFFER_BIT, EGL14.EGL_NONE};
                if (!EGL14.eglChooseConfig(d, want, 0, c, 0, 1, n, 0) || n[0] == 0) return;
                EGLContext x = EGL14.eglCreateContext(d, c[0], EGL14.EGL_NO_CONTEXT, new int[]{EGL14.EGL_CONTEXT_CLIENT_VERSION, 2, EGL14.EGL_NONE}, 0);
                EGLSurface s = EGL14.eglCreatePbufferSurface(d, c[0], new int[]{EGL14.EGL_WIDTH, 1, EGL14.EGL_HEIGHT, 1, EGL14.EGL_NONE}, 0);
                if (EGL14.eglMakeCurrent(d, s, s, x)) {
                    String name = GLES20.glGetString(GLES20.GL_RENDERER);
                    if (name != null) Native.info(Native.GPU, name);
                }
                EGL14.eglMakeCurrent(d, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_CONTEXT);
                EGL14.eglDestroySurface(d, s);
                EGL14.eglDestroyContext(d, x);
            }
        }.start();
    }
}
