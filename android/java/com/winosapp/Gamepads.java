package com.winosapp;

import android.util.SparseIntArray;
import android.view.InputDevice;
import android.view.KeyEvent;
import android.view.MotionEvent;

/** Collects the state of physical controllers and passes complete snapshots to Rust. */
final class Gamepads {
    private static final int[] KEYS = {
        KeyEvent.KEYCODE_BUTTON_A, KeyEvent.KEYCODE_BUTTON_B, KeyEvent.KEYCODE_BUTTON_X, KeyEvent.KEYCODE_BUTTON_Y, KeyEvent.KEYCODE_BUTTON_L1,
        KeyEvent.KEYCODE_BUTTON_R1, KeyEvent.KEYCODE_BUTTON_SELECT, KeyEvent.KEYCODE_BUTTON_START, KeyEvent.KEYCODE_BUTTON_THUMBL, KeyEvent.KEYCODE_BUTTON_THUMBR};
    private final SparseIntArray slots = new SparseIntArray();
    private final int[] buttons = new int[4];
    private final float[][] axes = new float[4][8];
    private final float[][] keyAxes = new float[4][8];

    private int slot(int device) {
        int s = slots.get(device, -1);
        if (s >= 0) return s;
        // Slots of controllers that were unplugged become free again.
        for (int i = slots.size() - 1; i >= 0; i--) if (InputDevice.getDevice(slots.keyAt(i)) == null) slots.removeAt(i);
        for (int i = 0; i < 4; i++) if (slots.indexOfValue(i) < 0) { slots.put(device, i); return i; }
        return -1;
    }
    private void send(int s, InputDevice d) {
        float[] a = axes[s].clone();
        for (int i = 4; i < 8; i++) if (keyAxes[s][i] != 0) a[i] = keyAxes[s][i];
        Native.pad(s, d == null ? "Controller" : d.getName(), buttons[s], a);
    }
    boolean key(KeyEvent e) {
        InputDevice d = e.getDevice();
        if (d == null || (d.getSources() & InputDevice.SOURCE_GAMEPAD) != InputDevice.SOURCE_GAMEPAD) return false;
        int c = e.getKeyCode();
        float v = e.getAction() == KeyEvent.ACTION_DOWN ? 1 : 0;
        int axis = -1;
        if (c == KeyEvent.KEYCODE_BUTTON_L2) axis = 4;
        else if (c == KeyEvent.KEYCODE_BUTTON_R2) axis = 5;
        else if (c == KeyEvent.KEYCODE_DPAD_LEFT) { axis = 6; v = -v; }
        else if (c == KeyEvent.KEYCODE_DPAD_RIGHT) axis = 6;
        else if (c == KeyEvent.KEYCODE_DPAD_UP) { axis = 7; v = -v; }
        else if (c == KeyEvent.KEYCODE_DPAD_DOWN) axis = 7;
        int bit = -1;
        for (int i = 0; i < KEYS.length; i++) if (KEYS[i] == c) bit = i;
        if (axis < 0 && bit < 0) return false;
        int s = slot(e.getDeviceId());
        if (s < 0) return true;
        if (axis >= 0) keyAxes[s][axis] = v;
        else if (v != 0) buttons[s] |= 1 << bit;
        else buttons[s] &= ~(1 << bit);
        send(s, d);
        return true;
    }
    private static float stick(MotionEvent e, int axis) {
        float v = e.getAxisValue(axis);
        InputDevice.MotionRange r = e.getDevice() == null ? null : e.getDevice().getMotionRange(axis, e.getSource());
        return Math.abs(v) <= (r == null ? 0.05f : Math.max(r.getFlat(), 0.05f)) ? 0 : v;
    }
    boolean motion(MotionEvent e) {
        int s = slot(e.getDeviceId());
        if (s < 0) return false;
        float[] a = axes[s];
        a[0] = stick(e, MotionEvent.AXIS_X); a[1] = stick(e, MotionEvent.AXIS_Y);
        a[2] = stick(e, MotionEvent.AXIS_Z); a[3] = stick(e, MotionEvent.AXIS_RZ);
        a[4] = Math.max(e.getAxisValue(MotionEvent.AXIS_LTRIGGER), e.getAxisValue(MotionEvent.AXIS_BRAKE));
        a[5] = Math.max(e.getAxisValue(MotionEvent.AXIS_RTRIGGER), e.getAxisValue(MotionEvent.AXIS_GAS));
        a[6] = e.getAxisValue(MotionEvent.AXIS_HAT_X); a[7] = e.getAxisValue(MotionEvent.AXIS_HAT_Y);
        send(s, e.getDevice());
        return true;
    }
}
