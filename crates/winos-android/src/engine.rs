//! One engine per process: a render thread for the interface and one that shows the guest screen.
use crate::window::Window;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use winos_runtime::Service;
use winos_ui::{App, HostCmd, HostEvent, Pick};

pub enum Msg {
    Event(HostEvent),
    Resize(i32, i32, f32),
    Phone(Option<PathBuf>),
    Redraw,
}
/// Area of the guest view in pixels; zero size hides it.
type Place = (i32, i32, i32, i32);

pub struct Engine {
    pub svc: Arc<Service>,
    pub tx: Mutex<Sender<Msg>>,
    pub ui_window: Mutex<Option<Window>>,
    pub guest_window: Mutex<Option<Window>>,
    /// Set when the guest surface was replaced and needs a full redraw.
    pub guest_fresh: Mutex<bool>,
    out: Mutex<Vec<String>>,
    out_ready: Condvar,
}

/// Fields are separated by U+001F; user text never contains it because it is stripped here.
fn encode(c: &HostCmd) -> String {
    let j = |v: &[&str]| v.iter().map(|s| s.replace('\u{1f}', " ")).collect::<Vec<_>>().join("\u{1f}");
    let b = |v: bool| if v { "1" } else { "0" };
    match c {
        HostCmd::PickFile(Pick::Program) => j(&["pick", "0", ""]),
        HostCmd::PickFile(Pick::Icon(id)) => j(&["pick", "1", id]),
        HostCmd::PickFile(Pick::Backup) => j(&["pick", "2", ""]),
        HostCmd::PickFile(Pick::Component) => j(&["pick", "3", ""]),
        HostCmd::SaveFile(p) => j(&["save", &p.to_string_lossy()]),
        HostCmd::Keyboard(v) => j(&["keyboard", b(*v)]),
        HostCmd::KeepAwake(v) => j(&["awake", b(*v)]),
        HostCmd::Landscape(v) => j(&["landscape", b(*v)]),
        HostCmd::CaptureMouse(v) => j(&["capture", b(*v)]),
        HostCmd::Bars { dark, top } => j(&["bars", b(*dark), b(*top)]),
        HostCmd::Foreground(t) => j(&["foreground", t.as_deref().unwrap_or("")]),
        HostCmd::CopyText(t) => j(&["copy", t]),
        HostCmd::ShareText(t) => j(&["share", t]),
        HostCmd::Shortcut { id, name } => j(&["shortcut", id, name]),
        HostCmd::StorageAccess => "storage".into(),
        HostCmd::Rumble(ms) => j(&["rumble", &ms.to_string()]),
        HostCmd::Leave => "leave".into(),
    }
}

impl Engine {
    pub fn start(svc: Arc<Service>, phone: Option<PathBuf>) -> Arc<Self> {
        let (tx, rx) = mpsc::channel();
        let e = Arc::new(Self {
            svc,
            tx: Mutex::new(tx),
            ui_window: Mutex::new(None),
            guest_window: Mutex::new(None),
            guest_fresh: Mutex::new(false),
            out: Mutex::default(),
            out_ready: Condvar::new(),
        });
        let (a, b) = (e.clone(), e.clone());
        let _ = std::thread::Builder::new().name("winos-ui".into()).spawn(move || a.ui_loop(rx, phone));
        let _ = std::thread::Builder::new().name("winos-guest".into()).spawn(move || b.guest_loop());
        e
    }
    pub fn send(&self, m: Msg) {
        let _ = self.tx.lock().unwrap().send(m);
    }
    fn push(&self, s: String) {
        self.out.lock().unwrap().push(s);
        self.out_ready.notify_one();
    }
    /// Blocks until there is a command for the platform. Called from a Java worker thread.
    pub fn next_command(&self) -> String {
        let mut q = self.out_ready.wait_while(self.out.lock().unwrap(), |q| q.is_empty()).unwrap();
        q.remove(0)
    }
    fn ui_loop(&self, rx: Receiver<Msg>, phone: Option<PathBuf>) {
        let mut app = App::new(self.svc.clone(), 720, 1280, 2.0, phone);
        let (mut last, mut busy, mut sized) = (Instant::now(), true, false);
        let mut scale = 2.0;
        let mut place: Place = (0, 0, 0, 0);
        loop {
            let mut events = vec![];
            let mut redraw = busy;
            let mut take = |m: Msg, app: &mut App| match m {
                Msg::Event(e) => events.push(e),
                Msg::Resize(w, h, s) => {
                    app.resize(w, h, s);
                    (sized, scale) = (true, s);
                }
                Msg::Phone(p) => app.set_phone(p),
                Msg::Redraw => {}
            };
            // While animating, frames follow the display; otherwise the thread sleeps.
            let wait = if busy { Duration::from_millis(15).saturating_sub(last.elapsed()) } else { Duration::from_millis(200) };
            match rx.recv_timeout(wait) {
                Ok(m) => {
                    take(m, &mut app);
                    redraw = true;
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => return,
            }
            while let Ok(m) = rx.try_recv() {
                take(m, &mut app);
                redraw = true;
            }
            if !redraw && !app.stale() {
                continue;
            }
            let dt = last.elapsed().as_secs_f32();
            last = Instant::now();
            busy = app.frame(events, dt);
            for c in app.take_cmds() {
                self.push(encode(&c));
            }
            let want = app.guest_view().map_or((0, 0, 0, 0), |r| {
                let p = |v: f32| (v * scale).round() as i32;
                (p(r.x), p(r.y), p(r.w), p(r.h))
            });
            if want != place {
                place = want;
                self.push(format!("guest\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}", want.0, want.1, want.2, want.3));
            }
            let mut w = self.ui_window.lock().unwrap();
            match w.as_mut().filter(|_| sized) {
                Some(w) => {
                    let c = app.canvas();
                    w.draw(c.w, c.h, None, |y, x, row| {
                        let o = (y * c.w + x) as usize;
                        row.copy_from_slice(&c.px[o..o + row.len()]);
                    });
                }
                // Nothing to draw on: wait for a surface instead of animating.
                None => busy = false,
            }
        }
    }
    fn guest_loop(&self) {
        let mut seen = 0;
        let mut current: Option<usize> = None;
        loop {
            let Some(s) = self.svc.session() else {
                current = None;
                std::thread::sleep(Duration::from_millis(100));
                continue;
            };
            let key = Arc::as_ptr(&s) as usize;
            let fresh = std::mem::take(&mut *self.guest_fresh.lock().unwrap()) || current != Some(key);
            if fresh {
                (seen, current) = (0, Some(key));
            }
            if self.guest_window.lock().unwrap().is_none() {
                std::thread::sleep(Duration::from_millis(30));
                continue;
            }
            let r = s.x.with_frame(seen, Duration::from_millis(100), |f| {
                let mut w = self.guest_window.lock().unwrap();
                let Some(w) = w.as_mut() else { return false };
                let d = std::mem::take(&mut f.damage);
                let dirty = (!fresh && d.w > 0 && d.h > 0).then_some((d.x, d.y, d.w, d.h));
                w.draw(f.w, f.h, dirty, |y, x, row| {
                    let o = (y * f.w + x) as usize;
                    for (p, s) in row.iter_mut().zip(&f.px[o..]) {
                        *p = [(s >> 16) as u8, (s >> 8) as u8, *s as u8, 255];
                    }
                })
            });
            if let Some((n, drawn)) = r {
                // A failed draw is retried in full once the surface is usable.
                if drawn {
                    seen = n
                } else {
                    *self.guest_fresh.lock().unwrap() = true
                }
            }
        }
    }
}
