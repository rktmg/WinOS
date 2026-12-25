//! Safe wrapper around `ANativeWindow` software rendering.
use jni_sys::{jobject, JNIEnv};
use std::ffi::c_void;

#[repr(C)]
struct Buffer {
    width: i32,
    height: i32,
    stride: i32,
    format: i32,
    bits: *mut c_void,
    reserved: [u32; 6],
}
#[repr(C)]
#[derive(Clone, Copy)]
struct ARect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}
extern "C" {
    fn ANativeWindow_fromSurface(env: *mut JNIEnv, surface: jobject) -> *mut c_void;
    fn ANativeWindow_release(w: *mut c_void);
    fn ANativeWindow_setBuffersGeometry(w: *mut c_void, width: i32, height: i32, format: i32) -> i32;
    fn ANativeWindow_lock(w: *mut c_void, out: *mut Buffer, dirty: *mut ARect) -> i32;
    fn ANativeWindow_unlockAndPost(w: *mut c_void) -> i32;
}
const RGBA_8888: i32 = 1;

pub struct Window {
    raw: *mut c_void,
    size: (i32, i32),
}
// SAFETY: ANativeWindow is reference counted and usable from any thread; access is serialised by a mutex.
unsafe impl Send for Window {}

impl Window {
    /// # Safety
    /// `env` and `surface` must be valid for the current JNI call.
    pub unsafe fn new(env: *mut JNIEnv, surface: jobject) -> Option<Self> {
        let raw = ANativeWindow_fromSurface(env, surface);
        (!raw.is_null()).then_some(Self { raw, size: (0, 0) })
    }
    /// Locks a `w` x `h` buffer and calls `row` for every line that must be redrawn, with the
    /// first column and the pixels to fill. The display scales the buffer to the view.
    pub fn draw(&mut self, w: i32, h: i32, dirty: Option<(i32, i32, i32, i32)>, mut row: impl FnMut(i32, i32, &mut [[u8; 4]])) -> bool {
        // SAFETY: `raw` is a live window; the buffer pointer is valid until unlockAndPost and every
        // slice stays inside the reported stride and height.
        unsafe {
            let mut whole = dirty.is_none();
            if self.size != (w, h) {
                if ANativeWindow_setBuffersGeometry(self.raw, w, h, RGBA_8888) != 0 {
                    return false;
                }
                self.size = (w, h);
                whole = true;
            }
            let mut d = match dirty.filter(|_| !whole) {
                Some((x, y, dw, dh)) => ARect { left: x, top: y, right: x + dw, bottom: y + dh },
                None => ARect { left: 0, top: 0, right: w, bottom: h },
            };
            let mut b: Buffer = std::mem::zeroed();
            if ANativeWindow_lock(self.raw, &mut b, &mut d) != 0 {
                return false;
            }
            if b.format == RGBA_8888 && !b.bits.is_null() {
                let (x0, x1) = (d.left.clamp(0, b.width.min(w)), d.right.clamp(0, b.width.min(w)));
                if x0 < x1 {
                    for y in d.top.max(0)..d.bottom.min(b.height).min(h) {
                        let p = b.bits.cast::<[u8; 4]>().add((y * b.stride + x0) as usize);
                        row(y, x0, std::slice::from_raw_parts_mut(p, (x1 - x0) as usize));
                    }
                }
            }
            ANativeWindow_unlockAndPost(self.raw) == 0
        }
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: releases the reference taken in `new`.
        unsafe { ANativeWindow_release(self.raw) }
    }
}
