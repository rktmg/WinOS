//! Server state, windows, input and the event loop. One thread owns everything.
use crate::shm::{Mapping, ShmTable};
use crate::surface::{Rect, Surface};
use crate::wire::*;
use crate::{keys, sock, Input, Shared, WindowInfo};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::io;
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

pub const ROOT: u32 = 0x40;
pub const VISUAL: u32 = 0x21;
pub const COLORMAP: u32 = 0x20;
pub const ID_MASK: u32 = 0x1f_ffff;
/// Frame pacing for composition and Present completion.
const FRAME: Duration = Duration::from_micros(16_600);
/// A client that stops reading is dropped once this much output is queued.
const MAX_QUEUED: usize = 64 << 20;
const MAX_REQUEST: usize = 64 << 20;

pub mod mask {
    pub const KEY_PRESS: u32 = 1;
    pub const KEY_RELEASE: u32 = 1 << 1;
    pub const BUTTON_PRESS: u32 = 1 << 2;
    pub const BUTTON_RELEASE: u32 = 1 << 3;
    pub const ENTER: u32 = 1 << 4;
    pub const LEAVE: u32 = 1 << 5;
    pub const MOTION: u32 = 1 << 6;
    pub const BUTTON_MOTION: u32 = 1 << 13;
    pub const EXPOSURE: u32 = 1 << 15;
    pub const VISIBILITY: u32 = 1 << 16;
    pub const STRUCTURE: u32 = 1 << 17;
    pub const SUBSTRUCTURE: u32 = 1 << 19;
    pub const FOCUS: u32 = 1 << 21;
    pub const PROPERTY: u32 = 1 << 22;
}

pub struct Prop {
    pub ty: u32,
    pub format: u8,
    pub data: Vec<u8>,
}

pub struct Window {
    pub parent: u32,
    /// Bottom to top.
    pub children: Vec<u32>,
    pub rect: Rect,
    pub border: u16,
    pub mapped: bool,
    pub input_only: bool,
    pub override_redirect: bool,
    pub bg: Option<u32>,
    /// Allocated on first drawing.
    pub surface: Option<Surface>,
    pub props: BTreeMap<u32, Prop>,
    pub masks: Vec<(usize, u32)>,
    pub do_not_propagate: u32,
    pub cursor: u32,
    pub owner: usize,
}

pub enum Pixmap {
    Local(Surface),
    /// GPU or shared buffer handed over through DRI3.
    Mapped {
        map: Mapping,
        stride: usize,
        w: i32,
        h: i32,
        depth: u8,
    },
}

#[derive(Clone)]
pub struct Gc {
    pub function: u8,
    pub fg: u32,
    pub bg: u32,
    pub exposures: bool,
    pub clip: Option<Vec<Rect>>,
    pub clip_x: i32,
    pub clip_y: i32,
}

#[derive(Clone)]
pub struct Cursor {
    pub w: i32,
    pub h: i32,
    pub hot: (i32, i32),
    /// ARGB, straight alpha.
    pub px: Vec<u32>,
}

pub enum Resource {
    Window(Window),
    Pixmap(Pixmap),
    Gc(Gc),
    Cursor(Cursor),
    Shm(Mapping),
    Fence {
        triggered: bool,
        map: Option<Mapping>,
    },
    Counter(i64),
    /// Known id without server-side behaviour (fonts, colormaps).
    Inert,
}

pub struct Client {
    pub stream: UnixStream,
    pub inbuf: Vec<u8>,
    pub fds: VecDeque<OwnedFd>,
    pub out: VecDeque<Packet>,
    pub queued: usize,
    pub seq: u16,
    pub ready: bool,
    pub dead: bool,
}
impl Client {
    pub fn send(&mut self, bytes: Vec<u8>, fd: Option<OwnedFd>) {
        self.queued += bytes.len();
        if self.queued > MAX_QUEUED {
            self.dead = true;
        }
        if !self.dead {
            self.out.push_back(Packet { bytes, at: 0, fd });
        }
    }
    fn flush(&mut self) {
        while let Some(p) = self.out.front_mut() {
            match sock::send_with_fd(&self.stream, &p.bytes[p.at..], p.fd.as_ref().map(|f| f.as_raw_fd())) {
                Ok(n) => {
                    p.fd = None;
                    p.at += n;
                    self.queued -= n;
                    if p.at == p.bytes.len() {
                        self.out.pop_front();
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => {
                    self.dead = true;
                    return;
                }
            }
        }
    }
}

pub struct Grab {
    pub client: usize,
    pub window: u32,
    pub mask: u32,
    pub owner_events: bool,
    pub implicit: bool,
    pub cursor: u32,
    pub confine: u32,
}

pub struct PresentSel {
    pub client: usize,
    pub window: u32,
    pub eid: u32,
    pub mask: u32,
}
/// Present completion waiting for the next frame tick.
pub struct Presented {
    pub window: u32,
    pub pixmap: u32,
    pub serial: u32,
    pub idle_fence: u32,
}
pub struct XiSel {
    pub client: usize,
    pub window: u32,
    pub mask: u32,
}

pub struct Server {
    pub w: i32,
    pub h: i32,
    pub res: HashMap<u32, Resource>,
    pub clients: BTreeMap<usize, Client>,
    next_client: usize,
    pub atoms: Vec<String>,
    pub atom_ids: HashMap<String, u32>,
    pub selections: HashMap<u32, (u32, usize)>,
    pub focus: u32,
    pub ptr: (i32, i32),
    pub ptr_window: u32,
    pub buttons: u16,
    pub keys_down: [bool; 256],
    pub caps: bool,
    pub num: bool,
    pub grab: Option<Grab>,
    pub shm: Arc<ShmTable>,
    pub damage: Rect,
    pub spare: Vec<(u8, u32)>,
    spare_next: usize,
    pub present: Vec<PresentSel>,
    pub presented: Vec<Presented>,
    pub xi: Vec<XiSel>,
    pub clipboard: String,
    shared: Arc<Shared>,
    start: Instant,
    windows_dirty: bool,
    default_cursor: Cursor,
    cursor_rect: Rect,
    canvas: Surface,
    backdrop: Surface,
}

fn arrow_cursor() -> Cursor {
    const ART: [&str; 19] = [
        "X",
        "XX",
        "X.X",
        "X..X",
        "X...X",
        "X....X",
        "X.....X",
        "X......X",
        "X.......X",
        "X........X",
        "X.........X",
        "X......XXXXX",
        "X...X..X",
        "X..XX..X",
        "X.X  X..X",
        "XX   X..X",
        "X     X..X",
        "      X..X",
        "       XX",
    ];
    let mut px = vec![0; 12 * 19];
    for (y, l) in ART.iter().enumerate() {
        for (x, c) in l.bytes().enumerate() {
            px[y * 12 + x] = match c {
                b'X' => 0xff10_1010,
                b'.' => 0xffff_ffff,
                _ => 0,
            };
        }
    }
    Cursor { w: 12, h: 19, hot: (0, 0), px }
}

impl Server {
    pub fn new(w: i32, h: i32, shm: Arc<ShmTable>, shared: Arc<Shared>) -> Self {
        let mut res = HashMap::new();
        res.insert(
            ROOT,
            Resource::Window(Window {
                parent: 0,
                children: vec![],
                rect: Rect::new(0, 0, w, h),
                border: 0,
                mapped: true,
                input_only: false,
                override_redirect: false,
                bg: Some(0),
                surface: None,
                props: BTreeMap::new(),
                masks: vec![],
                do_not_propagate: 0,
                cursor: 0,
                owner: 0,
            }),
        );
        res.insert(COLORMAP, Resource::Inert);
        let atoms: Vec<String> = PREDEFINED_ATOMS.iter().map(|s| s.to_string()).collect();
        let atom_ids = atoms.iter().enumerate().map(|(i, s)| (s.clone(), i as u32 + 1)).collect();
        Self {
            w,
            h,
            res,
            clients: BTreeMap::new(),
            next_client: 1,
            atoms,
            atom_ids,
            selections: HashMap::new(),
            focus: 1,
            ptr: (w / 2, h / 2),
            ptr_window: ROOT,
            buttons: 0,
            keys_down: [false; 256],
            caps: false,
            num: false,
            grab: None,
            shm,
            damage: Rect::new(0, 0, w, h),
            spare: vec![],
            spare_next: 0,
            present: vec![],
            presented: vec![],
            xi: vec![],
            clipboard: String::new(),
            shared,
            start: Instant::now(),
            windows_dirty: true,
            default_cursor: arrow_cursor(),
            cursor_rect: Rect::default(),
            canvas: Surface::new(w, h, 24),
            backdrop: crate::backdrop::render(w, h),
        }
    }

    pub fn now(&self) -> u32 {
        self.start.elapsed().as_millis() as u32 + 1
    }
    pub fn atom(&mut self, name: &str) -> u32 {
        if let Some(&a) = self.atom_ids.get(name) {
            return a;
        }
        self.atoms.push(name.into());
        let id = self.atoms.len() as u32;
        self.atom_ids.insert(name.into(), id);
        id
    }

    // ---- windows ---------------------------------------------------------
    pub fn win(&self, id: u32) -> XResult<&Window> {
        match self.res.get(&id) {
            Some(Resource::Window(w)) => Ok(w),
            _ => err(BAD_WINDOW, id),
        }
    }
    pub fn win_mut(&mut self, id: u32) -> XResult<&mut Window> {
        match self.res.get_mut(&id) {
            Some(Resource::Window(w)) => Ok(w),
            _ => err(BAD_WINDOW, id),
        }
    }
    /// Window rectangle in screen coordinates.
    pub fn abs_rect(&self, id: u32) -> Rect {
        let Ok(w) = self.win(id) else { return Rect::default() };
        let (mut r, mut p) = (w.rect, w.parent);
        while let Ok(w) = self.win(p) {
            r = r.offset(w.rect.x, w.rect.y);
            p = w.parent;
        }
        r
    }
    pub fn viewable(&self, mut id: u32) -> bool {
        while let Ok(w) = self.win(id) {
            if !w.mapped {
                return false;
            }
            if w.parent == 0 {
                return true;
            }
            id = w.parent;
        }
        false
    }
    pub fn add_damage(&mut self, r: Rect) {
        self.damage = self.damage.union(&r.intersect(&Rect::new(0, 0, self.w, self.h)));
    }
    /// Marks part of a window (window coordinates) for redraw.
    pub fn damage_window(&mut self, id: u32, r: Rect) {
        if self.viewable(id) {
            let a = self.abs_rect(id);
            self.add_damage(r.offset(a.x, a.y).intersect(&a));
        }
    }
    pub fn windows_changed(&mut self) {
        self.windows_dirty = true;
    }
    pub fn at_point(&self, x: i32, y: i32) -> u32 {
        let (mut id, mut ox, mut oy) = (ROOT, 0, 0);
        'down: while let Ok(w) = self.win(id) {
            for &c in w.children.iter().rev() {
                if let Ok(cw) = self.win(c) {
                    if cw.mapped && cw.rect.offset(ox, oy).contains(x, y) {
                        (ox, oy) = (ox + cw.rect.x, oy + cw.rect.y);
                        id = c;
                        continue 'down;
                    }
                }
            }
            break;
        }
        id
    }

    // ---- events ----------------------------------------------------------
    pub fn send_event(&mut self, client: usize, ev: &Out) {
        if let Some(c) = self.clients.get_mut(&client) {
            let mut b = ev.0.clone();
            b.resize(b.len().max(32), 0);
            b[2..4].copy_from_slice(&c.seq.to_le_bytes());
            c.send(b, None);
        }
    }
    /// Sends to every client that selected `m` on `id`.
    pub fn notify(&mut self, id: u32, m: u32, ev: &Out) {
        let to: Vec<usize> = match self.win(id) {
            Ok(w) => w.masks.iter().filter(|x| x.1 & m != 0).map(|x| x.0).collect(),
            Err(_) => return,
        };
        to.into_iter().for_each(|c| self.send_event(c, ev));
    }
    /// StructureNotify on the window and SubstructureNotify on its parent.
    pub fn notify_structure(&mut self, id: u32, build: impl Fn(u32) -> Out) {
        self.notify(id, mask::STRUCTURE, &build(id));
        if let Ok(p) = self.win(id).map(|w| w.parent) {
            self.notify(p, mask::SUBSTRUCTURE, &build(p));
        }
    }
    pub fn expose(&mut self, id: u32) {
        let Ok(w) = self.win(id) else { return };
        let (r, kids, io) = (w.rect, w.children.clone(), w.input_only);
        if !io {
            let ev = Out::event(12, 0).u32(id).u16(0).u16(0).u16(r.w as u16).u16(r.h as u16).u16(0);
            self.notify(id, mask::EXPOSURE, &ev);
        }
        for k in kids {
            if self.win(k).is_ok_and(|w| w.mapped) {
                self.expose(k);
            }
        }
    }
    pub fn state_mask(&self) -> u16 {
        let mut m = self.buttons;
        for (i, ks) in keys::MODIFIERS.iter().enumerate() {
            if i != 1 && i != 4 && ks.iter().any(|&k| k != 0 && self.keys_down[k as usize]) {
                m |= 1 << i;
            }
        }
        m | (self.caps as u16) << 1 | (self.num as u16) << 4
    }
    fn input_event(&self, code: u8, detail: u8, win: u32, child: u32) -> Out {
        let a = self.abs_rect(win);
        let (x, y) = self.ptr;
        Out::event(code, detail).u32(self.now()).u32(ROOT).u32(win).u32(child).i16(x).i16(y).i16(x - a.x).i16(y - a.y).u16(self.state_mask()).u8(1).u8(0)
    }
    /// Walks up from `from` to the first window where somebody selected `m`.
    fn find_target(&self, from: u32, m: u32) -> Option<(u32, u32, usize)> {
        let (mut id, mut child) = (from, 0);
        while let Ok(w) = self.win(id) {
            if let Some(&(c, _)) = w.masks.iter().find(|x| x.1 & m != 0) {
                return Some((id, child, c));
            }
            if w.do_not_propagate & m != 0 {
                return None;
            }
            child = id;
            id = w.parent;
        }
        None
    }
    fn deliver_pointer(&mut self, code: u8, detail: u8, m: u32) -> Option<(u32, usize)> {
        let normal = self.find_target(self.ptr_window, m);
        if let Some(g) = &self.grab {
            let (gc, gw, gm, oe) = (g.client, g.window, g.mask, g.owner_events);
            if oe {
                if let Some((w, ch, c)) = normal.filter(|t| t.2 == gc) {
                    let ev = self.input_event(code, detail, w, ch);
                    self.send_event(c, &ev);
                    return Some((w, c));
                }
            }
            if gm & m != 0 {
                let ev = self.input_event(code, detail, gw, 0);
                self.send_event(gc, &ev);
                return Some((gw, gc));
            }
            return None;
        }
        let (w, ch, c) = normal?;
        let ev = self.input_event(code, detail, w, ch);
        self.send_event(c, &ev);
        Some((w, c))
    }
    /// Re-evaluates which window is under the pointer and sends Enter/Leave.
    pub fn update_pointer_window(&mut self) {
        let new = self.at_point(self.ptr.0, self.ptr.1);
        let old = std::mem::replace(&mut self.ptr_window, new);
        if new == old {
            return;
        }
        for (win, code, m) in [(old, 8, mask::LEAVE), (new, 7, mask::ENTER)] {
            let mut ev = self.input_event(code, 3, win, 0);
            // mode = Normal, then same-screen and focus flags.
            ev.0[30] = 0;
            ev.0[31] = 2 | (self.focus == win) as u8;
            self.notify(win, m, &ev);
        }
    }
    pub fn move_pointer(&mut self, x: i32, y: i32) {
        let mut lim = Rect::new(0, 0, self.w, self.h);
        if let Some(g) = self.grab.as_ref().filter(|g| g.confine != 0) {
            let c = self.abs_rect(g.confine).intersect(&lim);
            if !c.is_empty() {
                lim = c;
            }
        }
        let p = (x.clamp(lim.x, lim.x + lim.w - 1), y.clamp(lim.y, lim.y + lim.h - 1));
        if p == self.ptr {
            return;
        }
        self.ptr = p;
        self.update_pointer_window();
        let m = mask::MOTION | if self.buttons != 0 { mask::BUTTON_MOTION | (self.buttons as u32) } else { 0 };
        self.deliver_pointer(6, 0, m);
    }
    pub fn set_focus(&mut self, to: u32) {
        let old = std::mem::replace(&mut self.focus, to);
        if old == to {
            return;
        }
        for (win, code) in [(old, 10), (to, 9)] {
            if win > 1 {
                self.notify(win, mask::FOCUS, &Out::event(code, 3).u32(win).u8(0));
            }
        }
        self.windows_changed();
    }
    fn key(&mut self, code: u8, down: bool) {
        // Modifier state in the event is the state before this key changes it.
        let from = match self.focus {
            0 => None,
            1 => Some(self.ptr_window),
            f => Some(f),
        };
        let m = if down { mask::KEY_PRESS } else { mask::KEY_RELEASE };
        if let Some((w, ch, c)) = from.and_then(|f| self.find_target(f, m)) {
            let ev = self.input_event(if down { 2 } else { 3 }, code, w, ch);
            self.send_event(c, &ev);
        }
        self.keys_down[code as usize] = down;
        match (code, down) {
            (66, true) => self.caps = !self.caps,
            (77, true) => self.num = !self.num,
            _ => {}
        }
    }
    fn type_char(&mut self, c: char) {
        let (code, shift) = match keys::key_for_char(c) {
            Some(k) => k,
            None => {
                let sym = keys::keysym_for_char(c);
                let code = match self.spare.iter().find(|s| s.1 == sym) {
                    Some(s) => s.0,
                    None => {
                        let code = keys::SPARE.start + (self.spare_next % keys::SPARE.len()) as u8;
                        self.spare_next += 1;
                        self.spare.retain(|s| s.0 != code);
                        self.spare.push((code, sym));
                        let ev = Out::event(34, 0).u8(1).u8(code).u8(1);
                        let all: Vec<usize> = self.clients.keys().copied().collect();
                        all.into_iter().for_each(|c| self.send_event(c, &ev));
                        code
                    }
                };
                (code, false)
            }
        };
        let had = self.keys_down[keys::SHIFT as usize];
        // Caps lock would invert letters, so shift is chosen against it.
        let shift = shift ^ (self.caps && c.is_ascii_alphabetic());
        if shift != had {
            self.key(keys::SHIFT, shift);
        }
        self.key(code, true);
        self.key(code, false);
        if shift != had {
            self.key(keys::SHIFT, had);
        }
    }
    fn raw_event(&mut self, evtype: u16, detail: u32, vals: Option<(i32, i32)>) {
        let to: Vec<usize> = self.xi.iter().filter(|s| s.mask & (1 << evtype) != 0).map(|s| s.client).collect();
        if to.is_empty() {
            return;
        }
        let mut ev = Out::default().u8(35).u8(crate::ext::XINPUT).u16(0).u32(if vals.is_some() { 9 } else { 0 });
        ev = ev.u16(evtype).u16(2).u32(self.now()).u32(detail).u16(2).u16(vals.is_some() as u16).u32(0).u32(0);
        if let Some((dx, dy)) = vals {
            ev = ev.u32(3);
            for v in [dx, dy, dx, dy] {
                ev = ev.u32(v as u32).u32(0);
            }
        }
        to.into_iter().for_each(|c| self.send_event(c, &ev));
    }
    fn button(&mut self, b: u8, down: bool) {
        if !(1..=7).contains(&b) {
            return;
        }
        let bit = if b <= 5 { 0x80u16 << b } else { 0 };
        if down {
            self.raw_event(15, b as u32, None);
            let hit = self.deliver_pointer(4, b, mask::BUTTON_PRESS);
            if let (None, Some((window, client))) = (&self.grab, hit) {
                let m = self.win(window).ok().and_then(|w| w.masks.iter().find(|x| x.0 == client).map(|x| x.1));
                self.grab = Some(Grab { client, window, mask: m.unwrap_or(0), owner_events: true, implicit: true, cursor: 0, confine: 0 });
            }
            self.buttons |= bit;
        } else {
            self.raw_event(16, b as u32, None);
            self.deliver_pointer(5, b, mask::BUTTON_RELEASE);
            self.buttons &= !bit;
            if self.buttons == 0 && self.grab.as_ref().is_some_and(|g| g.implicit) {
                self.grab = None;
                self.update_pointer_window();
            }
        }
    }
    fn client_message(&mut self, win: u32, protocol: &str) {
        let (wm, p, t) = (self.atom("WM_PROTOCOLS"), self.atom(protocol), self.now());
        if let Ok(owner) = self.win(win).map(|w| w.owner) {
            let mut ev = Out::event(33, 32).u32(win).u32(wm).u32(p).u32(t);
            ev.0[0] |= 0x80;
            self.send_event(owner, &ev);
        }
    }
    fn input(&mut self, i: Input) {
        match i {
            Input::Move(x, y) => self.move_pointer(x, y),
            Input::MoveBy(dx, dy) => {
                self.raw_event(17, 0, Some((dx, dy)));
                self.move_pointer(self.ptr.0 + dx, self.ptr.1 + dy);
            }
            Input::Button(b, d) => self.button(b, d),
            Input::Key(k, d) => {
                if self.keys_down[k as usize] || d {
                    self.key(k, d)
                }
            }
            Input::Char(c) => self.type_char(c),
            Input::ReleaseAll => {
                for k in 0..=255u8 {
                    if self.keys_down[k as usize] {
                        self.key(k, false);
                    }
                }
                (1..=5).filter(|b| self.buttons & (0x80 << b) != 0).collect::<Vec<u8>>().into_iter().for_each(|b| self.button(b, false));
            }
            Input::Clipboard(s) => {
                self.clipboard = s;
                let (a, t) = (self.atom("CLIPBOARD"), self.now());
                if let Some((w, c)) = self.selections.insert(a, (ROOT, 0)).filter(|o| o.1 != 0) {
                    self.send_event(c, &Out::event(29, 0).u32(t).u32(w).u32(a));
                }
            }
            Input::WindowSize(id, reply) => {
                let _ = reply.send(self.win(id).ok().map(|w| (w.rect.w, w.rect.h)));
            }
            Input::Present { window, w, h, px, done } => {
                let fits = w > 0 && h > 0 && px.len() == w as usize * h as usize;
                if fits && self.win(window).is_ok() {
                    let gc = Gc { function: 3, fg: 0, bg: 0, exposures: false, clip: None, clip_x: 0, clip_y: 0 };
                    let _ = self.blit(window, &gc, Rect::new(0, 0, w, h), &px);
                }
                let _ = done.send(());
            }
            Input::CloseWindow(w) => self.client_message(w, "WM_DELETE_WINDOW"),
            Input::ActivateWindow(w) => {
                self.client_message(w, "WM_TAKE_FOCUS");
            }
        }
    }

    // ---- composition -----------------------------------------------------
    fn paint(&self, id: u32, ox: i32, oy: i32, clip: Rect, out: &mut Surface) {
        let Ok(w) = self.win(id) else { return };
        if !w.mapped || w.input_only {
            return;
        }
        let r = w.rect.offset(ox, oy);
        let c = r.intersect(&clip);
        if c.is_empty() {
            return;
        }
        if let Some(s) = w.surface.as_ref().filter(|_| !self.is_desktop(id)) {
            for y in c.y..c.y + c.h {
                let sy = y - r.y;
                if sy < s.h {
                    let sx = (c.x - r.x) as usize;
                    let ex = ((c.x + c.w - r.x) as usize).min(s.w as usize);
                    if sx < ex {
                        out.row_mut(y)[c.x as usize..c.x as usize + ex - sx].copy_from_slice(&s.row(sy)[sx..ex]);
                    }
                }
            }
        } else if let Some(bg) = w.bg.filter(|_| id != ROOT && !self.is_desktop(id)) {
            out.fill(c, bg, 3);
        }
        for &k in &w.children {
            self.paint(k, r.x, r.y, c, out);
        }
    }
    /// Wine's virtual desktop: a full-screen root child owned by explorer. It stays invisible,
    /// so apps appear directly on the WinOS backdrop.
    pub fn is_desktop(&self, id: u32) -> bool {
        self.win(id).is_ok_and(|w| w.parent == ROOT && w.rect == Rect::new(0, 0, self.w, self.h) && self.class_of(w) == "explorer.exe")
    }
    fn class_of(&self, w: &Window) -> String {
        w.props.get(&67).map(|p| String::from_utf8_lossy(p.data.split(|&b| b == 0).next().unwrap_or(&[])).to_lowercase()).unwrap_or_default()
    }
    fn title_of(&self, w: &Window) -> String {
        let net = self.atom_ids.get("_NET_WM_NAME").and_then(|a| w.props.get(a)).filter(|p| !p.data.is_empty());
        net.or_else(|| w.props.get(&39)).map(|p| String::from_utf8_lossy(&p.data).trim_end_matches('\0').to_string()).unwrap_or_default()
    }
    fn current_cursor(&self) -> &Cursor {
        let mut id = match &self.grab {
            Some(g) if g.cursor != 0 => {
                if let Some(Resource::Cursor(c)) = self.res.get(&g.cursor) {
                    return c;
                }
                self.ptr_window
            }
            _ => self.ptr_window,
        };
        while let Ok(w) = self.win(id) {
            if let Some(Resource::Cursor(c)) = self.res.get(&w.cursor) {
                return c;
            }
            id = w.parent;
        }
        &self.default_cursor
    }
    fn compose(&mut self) {
        let screen = Rect::new(0, 0, self.w, self.h);
        let cur = self.current_cursor().clone();
        let place = Rect::new(self.ptr.0 - cur.hot.0, self.ptr.1 - cur.hot.1, cur.w, cur.h);
        if place != self.cursor_rect || !self.damage.intersect(&place).is_empty() {
            self.damage = self.damage.union(&self.cursor_rect.intersect(&screen)).union(&place.intersect(&screen));
            self.cursor_rect = place;
        }
        let d = std::mem::take(&mut self.damage);
        if !d.is_empty() {
            let mut canvas = std::mem::replace(&mut self.canvas, Surface::new(1, 1, 24));
            // Paint the colorful backdrop behind Windows apps first; anything mapped draws over it.
            for y in d.y..d.y + d.h {
                let (a, b) = (d.x as usize, (d.x + d.w) as usize);
                canvas.row_mut(y)[a..b].copy_from_slice(&self.backdrop.row(y)[a..b]);
            }
            self.paint(ROOT, 0, 0, d, &mut canvas);
            if self.shared.show_cursor.load(Ordering::Relaxed) {
                let c = place.intersect(&d);
                for y in c.y..c.y + c.h {
                    for x in c.x..c.x + c.w {
                        let p = cur.px[((y - place.y) * cur.w + x - place.x) as usize];
                        if p >> 24 != 0 {
                            canvas.row_mut(y)[x as usize] = p & 0xff_ffff;
                        }
                    }
                }
            }
            let mut f = self.shared.frame.lock().unwrap();
            for y in d.y..d.y + d.h {
                let (a, b) = ((y * self.w + d.x) as usize, (y * self.w + d.x + d.w) as usize);
                f.px[a..b].copy_from_slice(&canvas.px[a..b]);
            }
            f.seq += 1;
            f.damage = f.damage.union(&d);
            drop(f);
            self.shared.cond.notify_all();
            self.canvas = canvas;
        }
        self.finish_presents();
        if std::mem::take(&mut self.windows_dirty) {
            self.publish_windows();
        }
    }
    pub fn canvas(&self) -> &Surface {
        &self.canvas
    }
    fn publish_windows(&mut self) {
        let mut out = vec![];
        let root_kids = self.win(ROOT).map(|w| w.children.clone()).unwrap_or_default();
        for id in root_kids {
            let kids = if self.is_desktop(id) { self.win(id).map(|w| w.children.clone()).unwrap_or_default() } else { vec![id] };
            for k in kids {
                let Ok(w) = self.win(k) else { continue };
                if w.mapped && !w.input_only && w.rect.w > 1 && w.rect.h > 1 {
                    out.push(WindowInfo { id: k, title: self.title_of(w), class: self.class_of(w), rect: self.abs_rect(k), focused: self.focus == k });
                }
            }
        }
        *self.shared.windows.lock().unwrap() = out;
    }

    // ---- clients ---------------------------------------------------------
    pub fn id_base(client: usize) -> u32 {
        (client as u32) << 21
    }
    fn accept(&mut self, l: &UnixListener) {
        while let Ok((stream, _)) = l.accept() {
            // 11 bits of the 32-bit id space identify a client; ids are not reused while in use.
            let mut id = self.next_client;
            while id == 0 || id > 1023 || self.clients.contains_key(&id) {
                id = if id > 1023 { 1 } else { id + 1 };
                if self.clients.len() >= 1000 {
                    return;
                }
            }
            self.next_client = id + 1;
            if stream.set_nonblocking(true).is_ok() {
                self.clients.insert(id, Client { stream, inbuf: vec![], fds: VecDeque::new(), out: VecDeque::new(), queued: 0, seq: 0, ready: false, dead: false });
            }
        }
    }
    fn read_client(&mut self, id: usize, scratch: &mut [u8]) {
        let Some(c) = self.clients.get_mut(&id) else { return };
        // One bounded read per turn keeps a busy client from starving the others.
        match sock::recv_with_fds(&c.stream, scratch, &mut c.fds) {
            Ok(0) => c.dead = true,
            Ok(n) => c.inbuf.extend_from_slice(&scratch[..n]),
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted) => {}
            Err(_) => c.dead = true,
        }
        let mut buf = std::mem::take(&mut c.inbuf);
        let mut at = 0;
        while self.clients.get(&id).is_some_and(|c| !c.dead) {
            let b = &buf[at..];
            let ready = self.clients[&id].ready;
            if !ready {
                if b.len() < 12 {
                    break;
                }
                let (n, d) = (u16::from_le_bytes([b[6], b[7]]) as usize, u16::from_le_bytes([b[8], b[9]]) as usize);
                let total = 12 + n.next_multiple_of(4) + d.next_multiple_of(4);
                if b[0] != b'l' {
                    self.clients.get_mut(&id).unwrap().dead = true;
                    break;
                }
                if b.len() < total {
                    break;
                }
                at += total;
                self.setup_reply(id);
                continue;
            }
            if b.len() < 4 {
                break;
            }
            let short = u16::from_le_bytes([b[2], b[3]]) as usize * 4;
            let (head, total) = if short != 0 {
                (4, short)
            } else if b.len() < 8 {
                break;
            } else {
                (8, u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize * 4)
            };
            if total < head || total > MAX_REQUEST {
                self.clients.get_mut(&id).unwrap().dead = true;
                break;
            }
            if b.len() < total {
                break;
            }
            let c = self.clients.get_mut(&id).unwrap();
            c.seq = c.seq.wrapping_add(1);
            let (op, data) = (b[0], b[1]);
            if matches!(op, 22 | 24 | 25) && self.shared.trace.load(Ordering::Relaxed) {
                eprintln!("xserver: client {id} op {op} {:x?}", &b[4..b.len().min(48)]);
            }
            let body = &buf[at + head..at + total];
            if let Err(e) = self.dispatch(id, op, data, body) {
                self.send_error(id, e, op, data);
            }
            at += total;
        }
        buf.drain(..at);
        if let Some(c) = self.clients.get_mut(&id) {
            c.inbuf = buf;
        }
    }
    fn send_error(&mut self, id: usize, e: XError, op: u8, data: u8) {
        if self.shared.trace.load(Ordering::Relaxed) {
            eprintln!("xserver: client {id} request {op}/{data} -> error {} value {:#x}", e.code, e.value);
        }
        if let Some(c) = self.clients.get_mut(&id) {
            let minor = if op >= 128 { data as u16 } else { 0 };
            let b = Out::default().u8(0).u8(e.code).u16(c.seq).u32(e.value).u16(minor).u8(op).zero(21).0;
            c.send(b, None);
        }
    }
    fn setup_reply(&mut self, id: usize) {
        let vendor = b"WinOS";
        let mm = |px: i32| (px as f32 * 25.4 / 96.0) as u16;
        let mut o = Out::default().u8(1).u8(0).u16(11).u16(0).u16(0);
        o = o.u32(1).u32(Self::id_base(id)).u32(ID_MASK).u32(0).u16(vendor.len() as u16).u16(0xffff);
        o = o.u8(1).u8(3).u8(0).u8(0).u8(32).u8(32).u8(8).u8(255).u32(0).raw(vendor).pad4();
        for (depth, bpp) in [(1u8, 1u8), (24, 32), (32, 32)] {
            o = o.u8(depth).u8(bpp).u8(32).zero(5);
        }
        o = o.u32(ROOT).u32(COLORMAP).u32(0xff_ffff).u32(0).u32(0);
        o = o.u16(self.w as u16).u16(self.h as u16).u16(mm(self.w)).u16(mm(self.h)).u16(1).u16(1);
        o = o.u32(VISUAL).u8(0).u8(0).u8(24).u8(3);
        o = o.u8(24).u8(0).u16(1).u32(0);
        o = o.u32(VISUAL).u8(4).u8(8).u16(256).u32(0xff_0000).u32(0xff00).u32(0xff).u32(0);
        for d in [1u8, 32] {
            o = o.u8(d).u8(0).u16(0).u32(0);
        }
        let len = ((o.0.len() - 8) / 4) as u16;
        o.0[6..8].copy_from_slice(&len.to_le_bytes());
        let c = self.clients.get_mut(&id).unwrap();
        c.ready = true;
        c.send(o.0, None);
    }
    fn drop_client(&mut self, id: usize) {
        self.clients.remove(&id);
        if self.grab.as_ref().is_some_and(|g| g.client == id) {
            self.grab = None;
        }
        self.xi.retain(|s| s.client != id);
        self.present.retain(|s| s.client != id);
        self.selections.retain(|_, o| o.1 != id);
        let base = Self::id_base(id);
        let mine: Vec<u32> = self.res.keys().copied().filter(|r| r & !ID_MASK == base).collect();
        for r in &mine {
            if self.win(*r).is_ok() {
                self.destroy_window(*r);
            }
        }
        mine.iter().for_each(|r| {
            self.res.remove(r);
        });
        for r in self.res.values_mut() {
            if let Resource::Window(w) = r {
                w.masks.retain(|m| m.0 != id);
            }
        }
        self.windows_changed();
    }

    pub fn run(&mut self, l: UnixListener, wake: UnixStream, rx: mpsc::Receiver<Input>, stop: &AtomicBool) {
        let mut scratch = vec![0u8; 256 << 10];
        let mut last = Instant::now() - FRAME;
        while !stop.load(Ordering::Relaxed) {
            let ids: Vec<usize> = self.clients.keys().copied().collect();
            let mut fds = vec![(l.as_raw_fd(), false), (wake.as_raw_fd(), false)];
            fds.extend(self.clients.values().map(|c| (c.stream.as_raw_fd(), !c.out.is_empty())));
            let pending = !self.damage.is_empty() || !self.presented.is_empty() || self.windows_dirty;
            let wait = if pending { FRAME.saturating_sub(last.elapsed()).as_millis() as i32 } else { 1000 };
            let Ok(ready) = sock::poll(&fds, wait) else { break };
            if ready[0].0 {
                self.accept(&l);
            }
            if ready[1].0 {
                let _ = sock::recv_with_fds(&wake, &mut scratch[..64], &mut VecDeque::new());
            }
            let before = self.ptr;
            while let Ok(i) = rx.try_recv() {
                self.input(i);
            }
            if self.ptr != before {
                // Force a cursor repaint at the old place; `compose` adds the new one.
                self.damage = self.damage.union(&self.cursor_rect.intersect(&Rect::new(0, 0, self.w, self.h)));
                if self.damage.is_empty() {
                    self.damage = Rect::new(self.ptr.0, self.ptr.1, 1, 1);
                }
            }
            for (i, id) in ids.iter().enumerate() {
                if ready[i + 2].0 {
                    self.read_client(*id, &mut scratch);
                }
            }
            for c in self.clients.values_mut() {
                c.flush();
            }
            let dead: Vec<usize> = self.clients.iter().filter(|c| c.1.dead).map(|c| *c.0).collect();
            dead.into_iter().for_each(|d| self.drop_client(d));
            let pending = !self.damage.is_empty() || !self.presented.is_empty() || self.windows_dirty;
            if pending && last.elapsed() >= FRAME {
                last = Instant::now();
                self.compose();
                for c in self.clients.values_mut() {
                    c.flush();
                }
            }
            self.shared.client_count.store(self.clients.len(), Ordering::Relaxed);
        }
    }
    pub fn set_clipboard_out(&self, s: String) {
        *self.shared.clipboard_out.lock().unwrap() = Some(s);
    }
}
