//! The Vulkan bridge: `libwinosvk.so` (third_party/vortek) runs the phone's own Vulkan driver for Windows programs.
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use winos_core::{Error, Result};
use winos_xserver::XServer;

#[repr(C)]
struct Host {
    user: *mut c_void,
    window_size: unsafe extern "C" fn(*mut c_void, u32, *mut i16),
    present: unsafe extern "C" fn(*mut c_void, u32, *const u8, u32, u32, c_int),
}
type Start = unsafe extern "C" fn(*const c_char, *const c_char, *const c_char, *const c_void, *const Host) -> c_int;
type Stop = unsafe extern "C" fn();
type Probe = unsafe extern "C" fn(*const c_char, *mut c_char, usize) -> c_int;
struct Api {
    start: Start,
    stop: Stop,
    probe: Probe,
}

fn library() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(|| {
        // In the app the name alone finds the library; tools on a computer give the full path.
        let name = std::env::var_os("WINOS_VKBRIDGE").unwrap_or_else(|| "libwinosvk.so".into());
        let name = CString::new(name.as_bytes()).ok()?;
        // SAFETY: the name is a C string; the three symbols have the signatures in winos_vk.h.
        unsafe {
            let lib = libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
            if lib.is_null() {
                return None;
            }
            let (start, stop, probe) = (libc::dlsym(lib, c"winos_vk_start".as_ptr()), libc::dlsym(lib, c"winos_vk_stop".as_ptr()), libc::dlsym(lib, c"winos_vk_probe".as_ptr()));
            if start.is_null() || stop.is_null() || probe.is_null() {
                return None;
            }
            Some(Api {
                start: std::mem::transmute::<*mut c_void, Start>(start),
                stop: std::mem::transmute::<*mut c_void, Stop>(stop),
                probe: std::mem::transmute::<*mut c_void, Probe>(probe),
            })
        }
    })
    .as_ref()
}

/// Asks the system Vulkan driver what it can do, as `key=value` lines. `None` without the bridge library.
pub fn probe() -> Option<String> {
    let api = library()?;
    let mut text = vec![0u8; 32 * 1024];
    // SAFETY: the buffer and its length match; the library always terminates the string.
    unsafe { (api.probe)(std::ptr::null(), text.as_mut_ptr().cast(), text.len()) };
    Some(CStr::from_bytes_until_nul(&text).ok()?.to_string_lossy().into_owned())
}

/// Probes once. A driver that crashes the app while being asked is not asked again.
pub fn probe_guarded(marker: &Path) -> Option<String> {
    if marker.exists() {
        return Some("error=the graphics driver stopped WinOS during the last check\n".into());
    }
    library()?;
    let _ = std::fs::write(marker, b"checking");
    let text = probe();
    let _ = std::fs::remove_file(marker);
    text
}

unsafe extern "C" fn window_size(user: *mut c_void, window: u32, out: *mut i16) {
    // SAFETY: `user` is the server held by the running bridge and `out` has two elements.
    unsafe {
        let x = &*(user as *const Arc<XServer>);
        if let Some((w, h)) = x.window_size(window) {
            *out = w.clamp(0, i16::MAX as i32) as i16;
            *out.add(1) = h.clamp(0, i16::MAX as i32) as i16;
        }
    }
}
unsafe extern "C" fn present(user: *mut c_void, window: u32, pixels: *const u8, w: u32, h: u32, rgba: c_int) {
    if pixels.is_null() || w == 0 || h == 0 || w > 8192 || h > 8192 {
        return;
    }
    // SAFETY: the library passes w*h*4 readable bytes for the duration of the call.
    let (x, bytes) = unsafe { (&*(user as *const Arc<XServer>), std::slice::from_raw_parts(pixels, w as usize * h as usize * 4)) };
    let (r, b) = if rgba != 0 { (0, 2) } else { (2, 0) };
    let px = bytes.chunks_exact(4).map(|p| u32::from(p[r]) << 16 | u32::from(p[1]) << 8 | u32::from(p[b])).collect();
    x.present(window, w as i32, h as i32, px);
}

/// A running bridge. Dropping it stops the server.
pub struct Bridge {
    x: *mut Arc<XServer>,
    pub socket: PathBuf,
}
// SAFETY: the pointer is only dereferenced by the callbacks, and `XServer` is thread safe.
unsafe impl Send for Bridge {}
unsafe impl Sync for Bridge {}

impl Bridge {
    pub fn start(socket: &Path, cache: &Path, x: Arc<XServer>) -> Result<Self> {
        let api = library().ok_or_else(|| Error::Invalid("The graphics bridge is missing from this build".into()))?;
        let c = |p: &Path| CString::new(p.as_os_str().as_bytes()).map_err(|_| Error::Invalid("Bad graphics socket path".into()));
        let (path, dir) = (c(socket)?, c(cache)?);
        let x = Box::into_raw(Box::new(x));
        let host = Host { user: x.cast(), window_size, present };
        // SAFETY: the strings and the table are valid for the call; the server copies them.
        if unsafe { (api.start)(path.as_ptr(), std::ptr::null(), dir.as_ptr(), std::ptr::null(), &host) } != 0 {
            // SAFETY: the server did not start, so nothing else holds the pointer.
            drop(unsafe { Box::from_raw(x) });
            return Err(Error::Invalid("The graphics bridge could not start".into()));
        }
        Ok(Self { x, socket: socket.to_path_buf() })
    }
}
impl Drop for Bridge {
    fn drop(&mut self) {
        if let Some(api) = library() {
            // SAFETY: `stop` joins every thread that could call back.
            unsafe { (api.stop)() };
        }
        // SAFETY: created by `Box::into_raw` in `start`, and no callback can run any more.
        drop(unsafe { Box::from_raw(self.x) });
    }
}
