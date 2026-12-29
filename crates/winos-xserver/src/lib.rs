//! A small X11 server written for WinOS. Wine connects to it as to any X display; the
//! composed screen is exposed as a plain pixel buffer that Android copies to a surface.
mod backdrop;
mod ext;
pub mod keys;
mod requests;
mod server;
pub mod shm;
pub mod sock;
mod surface;
mod wire;

use std::io::{self, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::time::Duration;

pub use shm::ShmTable;
pub use surface::Rect;

/// Input injected by the host.
#[derive(Debug, Clone)]
pub enum Input {
    /// Absolute position in guest pixels.
    Move(i32, i32),
    /// Relative motion, also reported as raw input for mouse-look.
    MoveBy(i32, i32),
    /// Buttons: 1 left, 2 middle, 3 right, 4/5 wheel up/down.
    Button(u8, bool),
    /// X keycode.
    Key(u8, bool),
    Char(char),
    ReleaseAll,
    /// Text copied on the Android side.
    Clipboard(String),
    CloseWindow(u32),
    ActivateWindow(u32),
    /// Asks for a window's size. Answers `None` when there is no such window.
    WindowSize(u32, mpsc::Sender<Option<(i32, i32)>>),
    /// A frame drawn by the graphics chip, as `0x00RRGGBB`. Answered once it is on the window.
    Present {
        window: u32,
        w: i32,
        h: i32,
        px: Vec<u32>,
        done: mpsc::Sender<()>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct WindowInfo {
    pub id: u32,
    pub title: String,
    pub class: String,
    pub rect: Rect,
    pub focused: bool,
}

/// The composed screen. Pixels are `0x00RRGGBB`.
pub struct Frame {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
    pub seq: u64,
    /// Area changed since the consumer last cleared it.
    pub damage: Rect,
}

pub(crate) struct Shared {
    frame: Mutex<Frame>,
    cond: Condvar,
    windows: Mutex<Vec<WindowInfo>>,
    clipboard_out: Mutex<Option<String>>,
    client_count: AtomicUsize,
    show_cursor: AtomicBool,
    trace: AtomicBool,
}

/// Running display server. Dropping it stops the server.
pub struct XServer {
    shared: Arc<Shared>,
    tx: mpsc::Sender<Input>,
    wake: Mutex<UnixStream>,
    stop: Arc<AtomicBool>,
    threads: Vec<std::thread::JoinHandle<()>>,
}

impl XServer {
    /// Starts the X server on `x_socket` and the shared-memory server on `shm_socket`.
    pub fn start(x_socket: &Path, shm_socket: &Path, w: i32, h: i32) -> io::Result<Self> {
        if !(320..=8192).contains(&w) || !(200..=8192).contains(&h) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "unsupported screen size"));
        }
        let shared = Arc::new(Shared {
            frame: Mutex::new(Frame { w, h, px: vec![0; (w * h) as usize], seq: 0, damage: Rect::new(0, 0, w, h) }),
            cond: Condvar::new(),
            windows: Mutex::default(),
            clipboard_out: Mutex::default(),
            client_count: AtomicUsize::new(0),
            show_cursor: AtomicBool::new(true),
            trace: AtomicBool::new(std::env::var_os("WINOS_XTRACE").is_some()),
        });
        let stop = Arc::new(AtomicBool::new(false));
        let shm = Arc::new(ShmTable::default());
        let shm_thread = shm::spawn(shm_socket, shm.clone(), stop.clone())?;
        let listener = sock::listen(x_socket)?;
        let (wake, wake_rx) = UnixStream::pair()?;
        wake.set_nonblocking(true)?;
        wake_rx.set_nonblocking(true)?;
        let (tx, rx) = mpsc::channel();
        let (sh, st) = (shared.clone(), stop.clone());
        let main = std::thread::Builder::new().name("winos-x".into()).spawn(move || {
            server::Server::new(w, h, shm, sh.clone()).run(listener, wake_rx, rx, &st);
            sh.cond.notify_all();
        })?;
        Ok(Self { shared, tx, wake: Mutex::new(wake), stop, threads: vec![main, shm_thread] })
    }
    pub fn input(&self, i: Input) {
        if self.tx.send(i).is_ok() {
            let _ = self.wake.lock().unwrap().write(&[1]);
        }
    }
    pub fn window_size(&self, window: u32) -> Option<(i32, i32)> {
        let (tx, rx) = mpsc::channel();
        self.input(Input::WindowSize(window, tx));
        rx.recv_timeout(Duration::from_secs(1)).ok().flatten()
    }
    /// Draws one frame into a window and waits for it, so a fast renderer cannot queue without limit.
    pub fn present(&self, window: u32, w: i32, h: i32, px: Vec<u32>) {
        let (done, wait) = mpsc::channel();
        self.input(Input::Present { window, w, h, px, done });
        let _ = wait.recv_timeout(Duration::from_secs(1));
    }
    pub fn set_cursor_visible(&self, v: bool) {
        self.shared.show_cursor.store(v, Ordering::Relaxed);
    }
    /// Waits for a frame newer than `seen` and hands it to `f`. Returns the new sequence number.
    pub fn with_frame<R>(&self, seen: u64, wait: Duration, f: impl FnOnce(&mut Frame) -> R) -> Option<(u64, R)> {
        let g = self.shared.frame.lock().unwrap();
        let (mut g, _) = self.shared.cond.wait_timeout_while(g, wait, |f| f.seq <= seen && !self.stop.load(Ordering::Relaxed)).unwrap();
        (g.seq > seen).then(|| {
            let r = f(&mut g);
            (g.seq, r)
        })
    }
    pub fn windows(&self) -> Vec<WindowInfo> {
        self.shared.windows.lock().unwrap().clone()
    }
    /// Text most recently copied by a Windows app.
    pub fn take_clipboard(&self) -> Option<String> {
        self.shared.clipboard_out.lock().unwrap().take()
    }
    pub fn client_count(&self) -> usize {
        self.shared.client_count.load(Ordering::Relaxed)
    }
}
impl Drop for XServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.wake.lock().unwrap().write(&[1]);
        self.shared.cond.notify_all();
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}
