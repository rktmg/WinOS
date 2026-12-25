//! Functions called by `com.winosapp.Native`.
use crate::audio::AAudio;
use crate::engine::{Engine, Msg};
use crate::window::Window;
use jni_sys::*;
use std::ffi::c_void;
use std::fs::File;
use std::os::fd::FromRawFd;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use winos_runtime::core::assets::Assets;
use winos_runtime::gamepad::Pad;
use winos_runtime::probe::Device;
use winos_runtime::Service;
use winos_ui::play::{Phase, Touch};
use winos_ui::{HostEvent, Pick};

static ENGINE: OnceLock<Arc<Engine>> = OnceLock::new();

fn send(e: HostEvent) {
    if let Some(g) = ENGINE.get() {
        g.send(Msg::Event(e));
    }
}
fn log(text: &str) {
    extern "C" {
        fn __android_log_write(prio: i32, tag: *const libc::c_char, text: *const libc::c_char) -> i32;
    }
    if let Ok(t) = std::ffi::CString::new(text.replace('\0', " ")) {
        // SAFETY: both strings are NUL-terminated.
        unsafe { __android_log_write(6, c"WinOS".as_ptr(), t.as_ptr()) };
    }
}
/// Copies a Java string. UTF-16 is used because JNI's "UTF-8" encodes emoji differently.
unsafe fn string(env: *mut JNIEnv, s: jstring) -> String {
    if s.is_null() {
        return String::new();
    }
    let f = &**env;
    let n = f.GetStringLength.unwrap()(env, s);
    let mut v = vec![0u16; n as usize];
    f.GetStringRegion.unwrap()(env, s, 0, n, v.as_mut_ptr());
    String::from_utf16_lossy(&v)
}
unsafe fn java_string(env: *mut JNIEnv, s: &str) -> jstring {
    let v: Vec<u16> = s.encode_utf16().collect();
    (**env).NewString.unwrap()(env, v.as_ptr(), v.len() as jsize)
}
fn optional(s: String) -> Option<PathBuf> {
    (!s.is_empty()).then(|| s.into())
}

type S = jstring;

/// Starts the engine once per process; later calls (a recreated activity) keep it.
#[no_mangle]
pub unsafe extern "C" fn Java_com_winosapp_Native_init(env: *mut JNIEnv, _: jclass, files: S, apk: S, model: S, android: S, phone: S, offset: jint) -> jstring {
    let (files, apk, phone) = (string(env, files), string(env, apk), optional(string(env, phone)));
    let (model, android) = (string(env, model), string(env, android));
    if let Some(e) = ENGINE.get() {
        e.svc.set_host(phone, offset);
        return std::ptr::null_mut();
    }
    libc::signal(libc::SIGPIPE, libc::SIG_IGN);
    let crash = Path::new(&files).join("logs/crash.log");
    std::panic::set_hook(Box::new(move |i| {
        let t = format!("WinOS {} stopped: {i}\nthread {:?}\n", env!("CARGO_PKG_VERSION"), std::thread::current().name());
        log(&t);
        let _ = crash.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(&crash, t);
    }));
    let assets = match Assets::apk(Path::new(&apk)) {
        Ok(a) => a,
        Err(e) => return java_string(env, &e.to_string()),
    };
    let mut d = Device::detect();
    (d.model, d.android) = (model, android);
    let svc = Service::new(files.into(), assets, Arc::new(AAudio), d);
    svc.set_host(phone.clone(), offset);
    let _ = ENGINE.set(Engine::start(svc, phone));
    std::ptr::null_mut()
}
/// `which`: 0 interface, 1 guest. A null surface waits until drawing has stopped.
#[no_mangle]
pub unsafe extern "C" fn Java_com_winosapp_Native_surface(env: *mut JNIEnv, _: jclass, which: jint, surface: jobject, w: jint, h: jint, scale: jfloat) {
    let Some(e) = ENGINE.get() else { return };
    let win = if surface.is_null() { None } else { Window::new(env, surface) };
    let have = win.is_some();
    if which == 0 {
        *e.ui_window.lock().unwrap() = win;
        if have {
            e.send(Msg::Resize(w, h, scale));
        }
    } else {
        *e.guest_window.lock().unwrap() = win;
        *e.guest_fresh.lock().unwrap() = have;
    }
}
#[no_mangle]
pub unsafe extern "C" fn Java_com_winosapp_Native_touch(_: *mut JNIEnv, _: jclass, phase: jint, finger: jint, x: jfloat, y: jfloat, ms: jlong) {
    let phase = match phase {
        0 => Phase::Down,
        1 => Phase::Up,
        _ => Phase::Move,
    };
    // Only differences matter, so the clock is reduced to keep precision in f32.
    send(HostEvent::Touch(Touch { finger, phase, x, y, t: (ms % 10_000_000) as f32 / 1000.0 }));
}
#[no_mangle]
pub unsafe extern "C" fn Java_com_winosapp_Native_text(env: *mut JNIEnv, _: jclass, s: S) {
    send(HostEvent::Text(string(env, s)));
}
#[no_mangle]
pub unsafe extern "C" fn Java_com_winosapp_Native_key(_: *mut JNIEnv, _: jclass, code: jint, down: jboolean, ch: jint) {
    let ch = char::from_u32(ch as u32).filter(|c| !c.is_control());
    send(HostEvent::Key { code, down: down != 0, ch });
}
#[no_mangle]
pub unsafe extern "C" fn Java_com_winosapp_Native_mouse(_: *mut JNIEnv, _: jclass, kind: jint, x: jfloat, y: jfloat) {
    send(match kind {
        0 => HostEvent::MouseAt(x, y),
        1 => HostEvent::MouseBy(x, y),
        2 => HostEvent::MouseButton(x as u8, y != 0.0),
        _ => HostEvent::Wheel(y),
    });
}
/// Codes shared with `Native.java`.
#[no_mangle]
pub unsafe extern "C" fn Java_com_winosapp_Native_event(_: *mut JNIEnv, _: jclass, what: jint, a: jfloat, b: jfloat, c: jfloat, d: jfloat) {
    match what {
        0 => send(HostEvent::Back),
        1 => send(HostEvent::Pause),
        2 => send(HostEvent::Resume),
        3 => send(HostEvent::Dark(a != 0.0)),
        4 => send(HostEvent::Insets([a, b, c, d])),
        5 => send(HostEvent::KeyboardHeight(a)),
        6 => send(HostEvent::Backspace),
        7 => send(HostEvent::Enter),
        8 => {
            if let Some(s) = ENGINE.get().and_then(|e| e.svc.session()) {
                s.close();
            }
        }
        _ => {
            if let Some(e) = ENGINE.get() {
                e.send(Msg::Redraw);
            }
        }
    }
}
/// `axes`: left x/y, right x/y, left and right trigger, hat x/y. An empty name disconnects the slot.
#[no_mangle]
pub unsafe extern "C" fn Java_com_winosapp_Native_pad(env: *mut JNIEnv, _: jclass, slot: jint, name: S, buttons: jint, axes: jfloatArray) {
    let mut a = [0f32; 8];
    (**env).GetFloatArrayRegion.unwrap()(env, axes, 0, 8, a.as_mut_ptr());
    let name = string(env, name);
    let pad = Pad { buttons: buttons as u16, dpad: [a[7] < -0.5, a[6] > 0.5, a[7] > 0.5, a[6] < -0.5], axes: [a[0], a[1], a[2], a[3]], triggers: [a[4], a[5]] };
    send(HostEvent::Pad { slot: slot.max(0) as usize, name: (!name.is_empty()).then_some(name), pad });
}
/// Takes ownership of `fd`.
#[no_mangle]
pub unsafe extern "C" fn Java_com_winosapp_Native_picked(env: *mut JNIEnv, _: jclass, kind: jint, arg: S, name: S, fd: jint) {
    if fd < 0 {
        return;
    }
    let file = File::from_raw_fd(fd);
    let pick = match kind {
        0 => Pick::Program,
        1 => Pick::Icon(string(env, arg)),
        2 => Pick::Backup,
        _ => Pick::Component,
    };
    send(HostEvent::Picked { pick, name: string(env, name), file });
}
#[no_mangle]
pub unsafe extern "C" fn Java_com_winosapp_Native_info(env: *mut JNIEnv, _: jclass, what: jint, s: S) {
    let s = string(env, s);
    let Some(e) = ENGINE.get() else { return };
    match what {
        0 => e.svc.set_gpu_name(&s),
        1 => send(HostEvent::Clipboard(s)),
        2 => send(HostEvent::Launch(s)),
        _ => {
            let p = optional(s);
            e.svc.set_phone(p.clone());
            e.send(Msg::Phone(p));
        }
    }
}
/// Blocks until the interface asks the platform for something.
#[no_mangle]
pub unsafe extern "C" fn Java_com_winosapp_Native_next(env: *mut JNIEnv, _: jclass) -> jstring {
    match ENGINE.get() {
        Some(e) => {
            let s = e.next_command();
            java_string(env, &s)
        }
        None => std::ptr::null_mut(),
    }
}
#[no_mangle]
pub unsafe extern "C" fn JNI_OnLoad(_: *mut JavaVM, _: *mut c_void) -> jint {
    JNI_VERSION_1_6
}
