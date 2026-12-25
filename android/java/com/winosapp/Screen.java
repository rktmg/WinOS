package com.winosapp;

import android.content.Context;
import android.graphics.PixelFormat;
import android.text.InputType;
import android.view.InputDevice;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;

/** The interface surface. It lies above the guest surface and receives all input. */
final class Screen extends SurfaceView implements SurfaceHolder.Callback {
    private final Gamepads pads = new Gamepads();
    private int buttons;
    boolean playing;

    Screen(Context c) {
        super(c);
        setZOrderMediaOverlay(true);
        getHolder().setFormat(PixelFormat.RGBA_8888);
        getHolder().addCallback(this);
        setFocusable(true);
        setFocusableInTouchMode(true);
    }
    private float scale() { return getResources().getDisplayMetrics().density; }

    @Override public void surfaceCreated(SurfaceHolder h) {}
    @Override public void surfaceChanged(SurfaceHolder h, int f, int w, int he) { Native.surface(0, h.getSurface(), w, he, scale()); }
    @Override public void surfaceDestroyed(SurfaceHolder h) { Native.surface(0, null, 0, 0, 1); }

    @Override public boolean onTouchEvent(MotionEvent e) {
        float k = scale();
        if (e.isFromSource(InputDevice.SOURCE_MOUSE) && playing) return mouse(e);
        int a = e.getActionMasked(), i = e.getActionIndex();
        if (a == MotionEvent.ACTION_DOWN) requestFocus();
        if (a == MotionEvent.ACTION_DOWN || a == MotionEvent.ACTION_POINTER_DOWN) {
            Native.touch(0, e.getPointerId(i), e.getX(i) / k, e.getY(i) / k, e.getEventTime());
        } else if (a == MotionEvent.ACTION_UP || a == MotionEvent.ACTION_POINTER_UP) {
            Native.touch(1, e.getPointerId(i), e.getX(i) / k, e.getY(i) / k, e.getEventTime());
        } else if (a == MotionEvent.ACTION_CANCEL) {
            // Reported as a long, moved touch, so it never counts as a tap.
            for (int p = 0; p < e.getPointerCount(); p++) {
                Native.touch(2, e.getPointerId(p), -1000, -1000, e.getEventTime());
                Native.touch(1, e.getPointerId(p), -1000, -1000, e.getEventTime());
            }
        } else if (a == MotionEvent.ACTION_MOVE) {
            for (int p = 0; p < e.getPointerCount(); p++) Native.touch(2, e.getPointerId(p), e.getX(p) / k, e.getY(p) / k, e.getEventTime());
        }
        return true;
    }
    private boolean mouse(MotionEvent e) {
        float k = scale();
        Native.mouse(0, e.getX() / k, e.getY() / k);
        mouseButtons(e);
        return true;
    }
    private void mouseButtons(MotionEvent e) {
        int now = e.getActionMasked() == MotionEvent.ACTION_UP || e.getActionMasked() == MotionEvent.ACTION_CANCEL ? 0 : e.getButtonState();
        int[] map = {MotionEvent.BUTTON_PRIMARY, MotionEvent.BUTTON_TERTIARY, MotionEvent.BUTTON_SECONDARY};
        for (int b = 0; b < 3; b++) {
            boolean was = (buttons & map[b]) != 0, is = (now & map[b]) != 0;
            if (was != is) Native.mouse(2, b + 1, is ? 1 : 0);
        }
        buttons = now;
        if (e.getActionMasked() == MotionEvent.ACTION_SCROLL) Native.mouse(3, 0, e.getAxisValue(MotionEvent.AXIS_VSCROLL));
    }
    @Override public boolean onGenericMotionEvent(MotionEvent e) {
        if (e.isFromSource(InputDevice.SOURCE_JOYSTICK)) return pads.motion(e);
        if (!e.isFromSource(InputDevice.SOURCE_CLASS_POINTER)) return super.onGenericMotionEvent(e);
        if (playing) return mouse(e);
        if (e.getActionMasked() == MotionEvent.ACTION_SCROLL) Native.mouse(3, 0, e.getAxisValue(MotionEvent.AXIS_VSCROLL));
        return true;
    }
    /** Android 8 callback for a captured mouse: positions are movements. */
    public boolean onCapturedPointerEvent(MotionEvent e) {
        float x = e.getX(), y = e.getY();
        for (int h = 0; h < e.getHistorySize(); h++) { x += e.getHistoricalX(h); y += e.getHistoricalY(h); }
        if (x != 0 || y != 0) Native.mouse(1, x, y);
        mouseButtons(e);
        return true;
    }
    boolean key(KeyEvent e) {
        int c = e.getKeyCode();
        if (pads.key(e)) return true;
        if (c == KeyEvent.KEYCODE_BACK) {
            // The right mouse button arrives as "back" from some devices.
            if (e.isFromSource(InputDevice.SOURCE_MOUSE)) return true;
            if (e.getAction() == KeyEvent.ACTION_UP) Native.event(Native.BACK, 0, 0, 0, 0);
            return true;
        }
        if (c == KeyEvent.KEYCODE_VOLUME_UP || c == KeyEvent.KEYCODE_VOLUME_DOWN || c == KeyEvent.KEYCODE_VOLUME_MUTE || c == KeyEvent.KEYCODE_POWER || c == KeyEvent.KEYCODE_HOME) return false;
        if (e.getAction() == KeyEvent.ACTION_MULTIPLE) {
            if (e.getCharacters() != null) Native.text(e.getCharacters());
            return true;
        }
        Native.key(c, e.getAction() == KeyEvent.ACTION_DOWN, e.getUnicodeChar());
        return true;
    }
    @Override public boolean onCheckIsTextEditor() { return true; }
    @Override public InputConnection onCreateInputConnection(EditorInfo o) {
        // This variation makes keyboards commit every character instead of composing words.
        o.inputType = InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS | InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD;
        o.imeOptions = EditorInfo.IME_FLAG_NO_FULLSCREEN | EditorInfo.IME_FLAG_NO_EXTRACT_UI | EditorInfo.IME_ACTION_NONE;
        return new BaseInputConnection(this, false) {
            private String composing = "";
            private void put(String s) {
                int from = 0;
                for (int i = 0; i <= s.length(); i++) {
                    if (i == s.length() || s.charAt(i) == '\n') {
                        if (i > from) Native.text(s.substring(from, i));
                        if (i < s.length()) Native.event(Native.ENTER, 0, 0, 0, 0);
                        from = i + 1;
                    }
                }
            }
            private void erase(int n) { for (int i = 0; i < Math.min(n, 200); i++) Native.event(Native.BACKSPACE, 0, 0, 0, 0); }
            /** Replaces what a composing keyboard typed so far with its new version. */
            private void replace(String s) {
                int same = 0;
                while (same < s.length() && same < composing.length() && s.charAt(same) == composing.charAt(same)) same++;
                if (same > 0 && Character.isHighSurrogate(s.charAt(same - 1))) same--;
                erase(composing.codePointCount(same, composing.length()));
                put(s.substring(same));
            }
            @Override public boolean commitText(CharSequence s, int p) { replace(s.toString()); composing = ""; return true; }
            @Override public boolean setComposingText(CharSequence s, int p) { replace(s.toString()); composing = s.toString(); return true; }
            @Override public boolean finishComposingText() { composing = ""; return true; }
            @Override public boolean deleteSurroundingText(int before, int after) { erase(before); return true; }
            @Override public boolean performEditorAction(int a) { Native.event(Native.ENTER, 0, 0, 0, 0); return true; }
            @Override public boolean sendKeyEvent(KeyEvent e) { return key(e); }
        };
    }
}
