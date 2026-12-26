//! Extensions: BIG-REQUESTS, MIT-SHM, DRI3, Present, SYNC and XInput2 raw events.
use crate::server::*;
use crate::shm::Mapping;
use crate::surface::Rect;
use crate::wire::*;
use std::sync::atomic::Ordering;

pub const BIGREQ: u8 = 129;
pub const MITSHM: u8 = 130;
pub const DRI3: u8 = 131;
pub const PRESENT: u8 = 132;
pub const SYNC: u8 = 133;
pub const XINPUT: u8 = 134;
pub const GENERIC: u8 = 135;
/// Listed so that Wine enables OpenGL. Mesa renders in the client, so no GLX request reaches this server.
pub const GLX: u8 = 136;
const SHM_EVENT: u8 = 65;
const SHM_ERROR: u8 = 128;
const SYNC_EVENT: u8 = 70;
const SYNC_ERROR: u8 = 134;

/// `(name, major opcode, first event, first error)`
pub const TABLE: &[(&str, u8, u8, u8)] = &[
    ("BIG-REQUESTS", BIGREQ, 0, 0),
    ("MIT-SHM", MITSHM, SHM_EVENT, SHM_ERROR),
    ("DRI3", DRI3, 0, 0),
    ("Present", PRESENT, 0, 0),
    ("SYNC", SYNC, SYNC_EVENT, SYNC_ERROR),
    ("XInputExtension", XINPUT, 80, 140),
    ("Generic Event Extension", GENERIC, 0, 0),
    ("GLX", GLX, 95, 160),
];

pub fn lookup(name: &[u8]) -> Option<(u8, u8, u8)> {
    TABLE.iter().find(|e| e.0.as_bytes() == name).map(|e| (e.1, e.2, e.3))
}

fn ust() -> u64 {
    // SAFETY: clock_gettime writes one timespec.
    unsafe {
        let mut t: libc::timespec = std::mem::zeroed();
        libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t);
        t.tv_sec as u64 * 1_000_000 + t.tv_nsec as u64 / 1000
    }
}

impl Server {
    pub(crate) fn dispatch_ext(&mut self, c: usize, op: u8, minor: u8, r: &mut Req) -> XResult<()> {
        let seq = self.seq(c);
        match (op, minor) {
            (BIGREQ, 0) => self.reply(c, Out::reply(0, seq).u32(0x40_0000)),
            (MITSHM, _) => self.mit_shm(c, minor, r)?,
            (DRI3, _) => self.dri3(c, minor, r)?,
            (PRESENT, _) => self.present_ext(c, minor, r)?,
            (SYNC, _) => self.sync(c, minor, r)?,
            (XINPUT, _) => self.xinput(c, minor, r)?,
            (GENERIC, 0) => self.reply(c, Out::reply(0, seq).u16(1).u16(0)),
            _ => return err(BAD_REQUEST, op as u32),
        }
        Ok(())
    }

    fn mit_shm(&mut self, c: usize, minor: u8, r: &mut Req) -> XResult<()> {
        let seq = self.seq(c);
        match minor {
            0 => self.reply(c, Out::reply(0, seq).u16(1).u16(1).u16(0).u16(0).u8(2)),
            1 => {
                let (seg, shmid) = (r.u32()?, r.u32()?);
                self.check_new_id(c, seg)?;
                let Some(m) = self.shm.map(shmid) else { return err(BAD_ACCESS, shmid) };
                self.res.insert(seg, Resource::Shm(m));
            }
            2 => {
                let seg = r.u32()?;
                match self.res.get(&seg) {
                    Some(Resource::Shm(_)) => self.res.remove(&seg),
                    _ => return err(SHM_ERROR, seg),
                };
            }
            3 => {
                let (dst, gc) = (r.u32()?, r.u32()?);
                let (tw, _th, sx, sy) = (r.u16()? as usize, r.u16()?, r.u16()? as usize, r.u16()? as usize);
                let (w, h, dx, dy) = (r.u16()? as i32, r.u16()? as i32, r.i16()?, r.i16()?);
                let (depth, _fmt, notify) = (r.u8()?, r.u8()?, r.u8()?);
                r.skip(1)?;
                let (seg, off) = (r.u32()?, r.u32()?);
                let g = match self.res.get(&gc) {
                    Some(Resource::Gc(g)) => g.clone(),
                    _ => return err(BAD_GC, gc),
                };
                if depth < 24 || self.geometry(dst)?.2 < 24 {
                    return err(BAD_MATCH, depth as u32);
                }
                let Some(Resource::Shm(m)) = self.res.get(&seg) else { return err(SHM_ERROR, seg) };
                let mut raw = vec![0u8; w as usize * h as usize * 4];
                if w > 0 {
                    for (y, row) in raw.chunks_exact_mut(w as usize * 4).enumerate() {
                        if !m.read(off as usize + ((sy + y) * tw + sx) * 4, row) {
                            return err(BAD_VALUE, off);
                        }
                    }
                }
                let px: Vec<u32> = raw.chunks_exact(4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect();
                self.blit(dst, &g, Rect::new(dx, dy, w, h), &px)?;
                if notify != 0 {
                    let ev = Out::event(SHM_EVENT, 0).u32(dst).u16(3).u8(MITSHM).u8(0).u32(seg).u32(off);
                    self.send_event(c, &ev);
                }
            }
            _ => return err(BAD_REQUEST, minor as u32),
        }
        Ok(())
    }

    fn take_fd(&mut self, c: usize) -> XResult<std::os::fd::OwnedFd> {
        self.clients.get_mut(&c).and_then(|c| c.fds.pop_front()).ok_or(XError { code: BAD_VALUE, value: 0 })
    }
    fn dri3(&mut self, c: usize, minor: u8, r: &mut Req) -> XResult<()> {
        let seq = self.seq(c);
        match minor {
            0 => self.reply(c, Out::reply(0, seq).u32(1).u32(0)),
            1 => {
                let d = r.u32()?;
                self.geometry(d)?;
                // The guest driver opens the GPU node itself, so no descriptor is handed out.
                self.reply(c, Out::reply(0, seq));
            }
            2 | 7 => {
                let (id, _d) = (r.u32()?, r.u32()?);
                let fd = self.take_fd(c)?;
                let (w, h, stride, offset, depth);
                if minor == 2 {
                    r.skip(4)?;
                    (w, h, stride) = (r.u16()? as i32, r.u16()? as i32, r.u16()? as usize);
                    (offset, depth) = (0, r.u8()?);
                } else {
                    r.skip(4)?;
                    (w, h) = (r.u16()? as i32, r.u16()? as i32);
                    (stride, offset) = (r.u32()? as usize, r.u32()? as usize);
                    r.skip(24)?;
                    depth = r.u8()?;
                }
                self.check_new_id(c, id)?;
                if w == 0 || h == 0 || stride < w as usize * 4 || stride > 1 << 18 || offset > 1 << 30 {
                    return err(BAD_VALUE, stride as u32);
                }
                let map = Mapping::new(&fd, stride * h as usize, offset, false).or(err(BAD_ALLOC, id))?;
                self.res.insert(id, Resource::Pixmap(Pixmap::Mapped { map, stride, w, h, depth }));
            }
            4 => {
                let (_d, id, triggered) = (r.u32()?, r.u32()?, r.u8()? != 0);
                let fd = self.take_fd(c)?;
                self.check_new_id(c, id)?;
                let map = Mapping::new(&fd, 4, 0, true).or(err(BAD_ALLOC, id))?;
                self.res.insert(id, Resource::Fence { triggered, map: Some(map) });
            }
            _ => return err(BAD_REQUEST, minor as u32),
        }
        Ok(())
    }
    pub(crate) fn trigger_fence(&mut self, id: u32) {
        if let Some(Resource::Fence { triggered, map }) = self.res.get_mut(&id) {
            *triggered = true;
            if let Some(f) = map.as_ref().and_then(|m| m.atomic_i32()) {
                // xshmfence protocol: 0 idle, 1 triggered, -1 somebody waits on the futex.
                if f.swap(1, Ordering::SeqCst) == -1 {
                    // SAFETY: wakes waiters on an address inside a live mapping.
                    unsafe { libc::syscall(libc::SYS_futex, f.as_ptr(), libc::FUTEX_WAKE, i32::MAX) };
                }
            }
        }
    }

    fn present_ext(&mut self, c: usize, minor: u8, r: &mut Req) -> XResult<()> {
        let seq = self.seq(c);
        match minor {
            0 => self.reply(c, Out::reply(0, seq).u32(1).u32(0)),
            1 => {
                let (window, pixmap, serial) = (r.u32()?, r.u32()?, r.u32()?);
                r.skip(8)?;
                let (x, y) = (r.i16()?, r.i16()?);
                r.skip(8)?;
                let idle_fence = r.u32()?;
                self.win(window)?;
                let (w, h, _) = self.geometry(pixmap).or(err(BAD_PIXMAP, pixmap))?;
                let px = self.read_pixels(pixmap, Rect::new(0, 0, w, h))?;
                let g = Gc { function: 3, fg: 0, bg: 0, exposures: false, clip: None, clip_x: 0, clip_y: 0 };
                self.blit(window, &g, Rect::new(x, y, w, h), &px)?;
                self.presented.push(Presented { window, pixmap, serial, idle_fence });
            }
            2 => {
                let (window, serial) = (r.u32()?, r.u32()?);
                self.win(window)?;
                self.complete(window, serial, 1);
            }
            3 => {
                let (eid, window, m) = (r.u32()?, r.u32()?, r.u32()?);
                self.win(window)?;
                self.present.retain(|p| p.eid != eid);
                if m != 0 {
                    self.present.push(PresentSel { client: c, window, eid, mask: m });
                }
            }
            4 => self.reply(c, Out::reply(0, seq).u32(0)),
            _ => return err(BAD_REQUEST, minor as u32),
        }
        Ok(())
    }
    fn present_event(&mut self, window: u32, kind: u16, build: impl Fn(Out) -> Out) {
        let to: Vec<(usize, u32)> = self.present.iter().filter(|p| p.window == window && p.mask & (1 << kind) != 0).map(|p| (p.client, p.eid)).collect();
        for (c, eid) in to {
            let mut ev = build(Out::default().u8(35).u8(PRESENT).u16(0).u32(0).u16(kind).u16(0).u32(eid).u32(window));
            let extra = (ev.0.len().max(32) - 32) as u32 / 4;
            ev.0[4..8].copy_from_slice(&extra.to_le_bytes());
            self.send_event(c, &ev);
        }
    }
    fn complete(&mut self, window: u32, serial: u32, kind: u8) {
        let t = ust();
        self.present_event(window, 1, |mut o| {
            o.0[10] = kind;
            o.u32(serial).u64(t).u64(t / 16_666)
        });
    }
    pub(crate) fn present_configure(&mut self, window: u32, r: Rect) {
        self.present_event(window, 0, |o| {
            let o = o.i16(r.x).i16(r.y).u16(r.w as u16).u16(r.h as u16).u16(0).u16(0);
            o.u16(r.w as u16).u16(r.h as u16).u32(0)
        });
    }
    /// Reports finished presents once per frame, which paces clients to the display.
    pub(crate) fn finish_presents(&mut self) {
        for p in std::mem::take(&mut self.presented) {
            self.complete(p.window, p.serial, 0);
            self.trigger_fence(p.idle_fence);
            self.present_event(p.window, 2, |o| o.u32(p.serial).u32(p.pixmap).u32(p.idle_fence));
        }
    }

    fn sync(&mut self, c: usize, minor: u8, r: &mut Req) -> XResult<()> {
        let seq = self.seq(c);
        match minor {
            0 => self.reply(c, Out::reply(0, seq).u8(3).u8(1)),
            1 => self.reply(c, Out::reply(0, seq).u32(0)),
            2 => {
                let id = r.u32()?;
                self.check_new_id(c, id)?;
                let (hi, lo) = (r.u32()?, r.u32()?);
                self.res.insert(id, Resource::Counter((hi as i64) << 32 | lo as i64));
            }
            3 | 4 => {
                let (id, hi, lo) = (r.u32()?, r.u32()?, r.u32()?);
                let v = (hi as i64) << 32 | lo as i64;
                match self.res.get_mut(&id) {
                    Some(Resource::Counter(x)) => *x = if minor == 3 { v } else { x.wrapping_add(v) },
                    _ => return err(SYNC_ERROR, id),
                }
            }
            5 => {
                let id = r.u32()?;
                let Some(Resource::Counter(v)) = self.res.get(&id) else { return err(SYNC_ERROR, id) };
                let o = Out::reply(0, seq).u32((*v >> 32) as u32).u32(*v as u32);
                self.reply(c, o);
            }
            6 | 17 => {
                let id = r.u32()?;
                if matches!(self.res.get(&id), Some(Resource::Counter(_) | Resource::Fence { .. })) {
                    self.res.remove(&id);
                }
            }
            14 => {
                let (_d, id, triggered) = (r.u32()?, r.u32()?, r.u8()? != 0);
                self.check_new_id(c, id)?;
                self.res.insert(id, Resource::Fence { triggered, map: None });
            }
            15 => {
                let id = r.u32()?;
                self.trigger_fence(id);
            }
            16 => {
                let id = r.u32()?;
                match self.res.get_mut(&id) {
                    Some(Resource::Fence { triggered, .. }) => *triggered = false,
                    _ => return err(SYNC_ERROR + 2, id),
                }
            }
            18 => {
                let id = r.u32()?;
                let Some(Resource::Fence { triggered, .. }) = self.res.get(&id) else { return err(SYNC_ERROR + 2, id) };
                let t = *triggered as u8;
                self.reply(c, Out::reply(0, seq).u8(t));
            }
            _ => return err(BAD_REQUEST, minor as u32),
        }
        Ok(())
    }

    fn xinput(&mut self, c: usize, minor: u8, r: &mut Req) -> XResult<()> {
        let seq = self.seq(c);
        match minor {
            1 => self.reply(c, Out::reply(1, seq).u16(2).u16(1).u8(1)),
            45 => self.reply(c, Out::reply(0, seq).u8(1).u8(0).u16(2)),
            46 => {
                let (window, n) = (r.u32()?, r.u16()?);
                r.skip(2)?;
                self.win(window)?;
                for _ in 0..n {
                    let (_dev, len) = (r.u16()?, r.u16()?);
                    let mut m = 0;
                    for i in 0..len {
                        let v = r.u32()?;
                        if i == 0 {
                            m = v;
                        }
                    }
                    self.xi.retain(|s| !(s.client == c && s.window == window));
                    if m != 0 {
                        self.xi.push(XiSel { client: c, window, mask: m });
                    }
                }
            }
            47 => self.reply(c, Out::reply(0, seq).u16(2).u16(1)),
            48 => {
                let name = b"WinOS pointer";
                let mut o = Out::reply(0, seq).u16(1).zero(22);
                o = o.u16(2).u16(1).u16(3).u16(3).u16(name.len() as u16).u8(1).u8(0).raw(name).pad4();
                // Button class: five buttons, one mask word, no labels.
                o = o.u16(1).u16(8).u16(2).u16(5).u32(0).zero(20);
                for axis in 0..2 {
                    o = o.u16(2).u16(11).u16(2).u16(axis).u32(0).zero(24).u32(1).u8(0).zero(3);
                }
                self.reply(c, o);
            }
            _ => return err(BAD_REQUEST, minor as u32),
        }
        Ok(())
    }
}
