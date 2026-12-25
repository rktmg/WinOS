//! Core protocol requests.
use crate::keys;
use crate::server::*;
use crate::surface::{rop, Rect, Surface};
use crate::wire::*;
use std::collections::BTreeMap;

const MAX_DIM: i32 = 16384;

/// Expands 1-bit scanlines (LSB first, 32-bit padded) to one `u32` per pixel.
fn unpack_bits(row: &[u8], w: i32) -> Vec<u32> {
    (0..w as usize).map(|x| (row[x / 8] >> (x % 8) & 1) as u32).collect()
}
fn unpack32(row: &[u8]) -> Vec<u32> {
    row.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect()
}
fn stride(w: i32, depth: u8) -> usize {
    if depth == 1 { (w as usize).div_ceil(32) * 4 } else { w as usize * 4 }
}

impl Server {
    pub(crate) fn seq(&self, c: usize) -> u16 {
        self.clients.get(&c).map_or(0, |c| c.seq)
    }
    pub(crate) fn reply(&mut self, c: usize, o: Out) {
        if let Some(c) = self.clients.get_mut(&c) {
            c.send(o.finish(), None);
        }
    }
    pub(crate) fn check_new_id(&self, c: usize, id: u32) -> XResult<()> {
        if id & !ID_MASK != Self::id_base(c) || self.res.contains_key(&id) { err(BAD_ID, id) } else { Ok(()) }
    }
    fn gc(&self, id: u32) -> XResult<&Gc> {
        match self.res.get(&id) {
            Some(Resource::Gc(g)) => Ok(g),
            _ => err(BAD_GC, id),
        }
    }
    /// `(width, height, depth)` of any drawable.
    pub(crate) fn geometry(&self, id: u32) -> XResult<(i32, i32, u8)> {
        match self.res.get(&id) {
            Some(Resource::Window(w)) => Ok((w.rect.w, w.rect.h, 24)),
            Some(Resource::Pixmap(Pixmap::Local(s))) => Ok((s.w, s.h, s.depth)),
            Some(Resource::Pixmap(Pixmap::Mapped { w, h, depth, .. })) => Ok((*w, *h, *depth)),
            _ => err(BAD_DRAWABLE, id),
        }
    }
    /// Reads pixels out of any drawable.
    pub(crate) fn read_pixels(&self, id: u32, r: Rect) -> XResult<Vec<u32>> {
        if r.w > MAX_DIM || r.h > MAX_DIM {
            return err(BAD_VALUE, 0);
        }
        Ok(match self.res.get(&id) {
            Some(Resource::Window(_)) if id == ROOT || self.is_desktop(id) => self.canvas().extract(r),
            Some(Resource::Window(w)) => match &w.surface {
                Some(s) => s.extract(r),
                None => vec![w.bg.unwrap_or(0); (r.w * r.h) as usize],
            },
            Some(Resource::Pixmap(Pixmap::Local(s))) => s.extract(r),
            Some(Resource::Pixmap(Pixmap::Mapped { map, stride, w, h, .. })) => {
                let mut out = vec![0u32; (r.w * r.h) as usize];
                let c = r.intersect(&Rect::new(0, 0, *w, *h));
                let mut row = vec![0u8; c.w as usize * 4];
                for y in c.y..c.y + c.h {
                    if map.read(y as usize * stride + c.x as usize * 4, &mut row) {
                        let o = ((y - r.y) * r.w + c.x - r.x) as usize;
                        out[o..o + c.w as usize].copy_from_slice(&unpack32(&row));
                    }
                }
                out
            }
            _ => return err(BAD_DRAWABLE, id),
        })
    }
    /// Runs `f` on the drawable's surface and damages `area` when it is a window.
    pub(crate) fn draw(&mut self, id: u32, area: Rect, f: impl FnOnce(&mut Surface)) -> XResult<()> {
        match self.res.get_mut(&id) {
            Some(Resource::Window(w)) => {
                if w.input_only {
                    return err(BAD_MATCH, id);
                }
                let (rw, rh, bg) = (w.rect.w, w.rect.h, w.bg.unwrap_or(0));
                f(w.surface.get_or_insert_with(|| {
                    let mut s = Surface::new(rw, rh, 24);
                    s.px.fill(bg);
                    s
                }));
                self.damage_window(id, area);
                Ok(())
            }
            Some(Resource::Pixmap(Pixmap::Local(s))) => {
                f(s);
                Ok(())
            }
            Some(Resource::Pixmap(_)) => err(BAD_ACCESS, id),
            _ => err(BAD_DRAWABLE, id),
        }
    }
    /// Clip rectangles of a GC in drawable coordinates.
    fn clips(g: &Gc) -> Vec<Rect> {
        match &g.clip {
            None => vec![Rect::new(-32768, -32768, 98304, 98304)],
            Some(v) => v.iter().map(|r| r.offset(g.clip_x, g.clip_y)).collect(),
        }
    }
    pub(crate) fn blit(&mut self, dst: u32, g: &Gc, r: Rect, px: &[u32]) -> XResult<()> {
        let (clips, f) = (Self::clips(g), g.function);
        self.draw(dst, r, |s| {
            for c in &clips {
                let v = r.intersect(c).intersect(&s.bounds());
                for y in v.y..v.y + v.h {
                    let o = ((y - r.y) * r.w) as usize;
                    s.blit_row(r.x, y, &px[o..o + r.w as usize], c, f);
                }
            }
        })
    }
    fn fill_rects(&mut self, dst: u32, g: &Gc, rects: &[Rect]) -> XResult<()> {
        let (clips, f, fg) = (Self::clips(g), g.function, g.fg);
        let area = rects.iter().fold(Rect::default(), |a, r| a.union(r));
        self.draw(dst, area, |s| {
            for r in rects {
                clips.iter().for_each(|c| {
                    s.fill(r.intersect(c), fg, f);
                });
            }
        })
    }

    // ---- window requests -------------------------------------------------
    fn window_values(&mut self, c: usize, id: u32, r: &mut Req) -> XResult<()> {
        let m = r.u32()?;
        for bit in 0..15 {
            if m & (1 << bit) == 0 {
                continue;
            }
            let v = r.u32()?;
            match bit {
                0 if v == 0 => self.win_mut(id)?.bg = None,
                0 => self.win_mut(id)?.bg = Some(0),
                1 => self.win_mut(id)?.bg = Some(v & 0xff_ffff),
                9 => self.win_mut(id)?.override_redirect = v != 0,
                11 => {
                    let w = self.win_mut(id)?;
                    w.masks.retain(|x| x.0 != c);
                    if v != 0 {
                        w.masks.push((c, v));
                    }
                }
                12 => self.win_mut(id)?.do_not_propagate = v,
                14 => {
                    self.win_mut(id)?.cursor = v;
                    let p = self.ptr;
                    self.add_damage(Rect::new(p.0, p.1, 1, 1));
                }
                _ => {}
            }
        }
        Ok(())
    }
    fn create_window(&mut self, c: usize, r: &mut Req) -> XResult<()> {
        let (id, parent) = (r.u32()?, r.u32()?);
        let rect = Rect::new(r.i16()?, r.i16()?, r.u16()? as i32, r.u16()? as i32);
        let (border, class) = (r.u16()?, r.u16()?);
        r.skip(4)?;
        self.check_new_id(c, id)?;
        let parent_io = self.win(parent)?.input_only;
        if rect.w == 0 || rect.h == 0 || rect.w > MAX_DIM || rect.h > MAX_DIM {
            return err(BAD_VALUE, 0);
        }
        self.res.insert(
            id,
            Resource::Window(Window {
                parent,
                children: vec![],
                rect,
                border,
                mapped: false,
                input_only: class == 2 || (class == 0 && parent_io),
                override_redirect: false,
                bg: None,
                surface: None,
                props: BTreeMap::new(),
                masks: vec![],
                do_not_propagate: 0,
                cursor: 0,
                owner: c,
            }),
        );
        self.win_mut(parent)?.children.push(id);
        self.window_values(c, id, r)?;
        let or = self.win(id)?.override_redirect as u8;
        let ev = Out::event(16, 0).u32(parent).u32(id).i16(rect.x).i16(rect.y);
        self.notify(parent, mask::SUBSTRUCTURE, &ev.u16(rect.w as u16).u16(rect.h as u16).u16(border).u8(or));
        Ok(())
    }
    fn map_window(&mut self, id: u32) -> XResult<()> {
        if std::mem::replace(&mut self.win_mut(id)?.mapped, true) {
            return Ok(());
        }
        let or = self.win(id)?.override_redirect as u8;
        self.notify_structure(id, |to| Out::event(19, 0).u32(to).u32(id).u8(or));
        if self.viewable(id) {
            self.notify(id, mask::VISIBILITY, &Out::event(15, 0).u32(id).u8(0));
            self.expose(id);
            let a = self.abs_rect(id);
            self.add_damage(a);
        }
        self.windows_changed();
        self.update_pointer_window();
        Ok(())
    }
    fn unmap_window(&mut self, id: u32) -> XResult<()> {
        let a = self.abs_rect(id);
        if id == ROOT || !std::mem::replace(&mut self.win_mut(id)?.mapped, false) {
            return Ok(());
        }
        self.notify_structure(id, |to| Out::event(18, 0).u32(to).u32(id).u8(0));
        if self.focus > 1 && !self.viewable(self.focus) {
            let p = self.win(id)?.parent;
            self.set_focus(if p == 0 { 1 } else { p });
        }
        if self.grab.as_ref().is_some_and(|g| !self.viewable(g.window)) {
            self.grab = None;
        }
        self.add_damage(a);
        self.windows_changed();
        self.update_pointer_window();
        Ok(())
    }
    pub(crate) fn destroy_window(&mut self, id: u32) {
        if id == ROOT || self.win(id).is_err() {
            return;
        }
        let _ = self.unmap_window(id);
        for k in self.win(id).map(|w| w.children.clone()).unwrap_or_default() {
            self.destroy_window(k);
        }
        self.notify_structure(id, |to| Out::event(17, 0).u32(to).u32(id));
        if let Ok(p) = self.win(id).map(|w| w.parent) {
            if let Ok(p) = self.win_mut(p) {
                p.children.retain(|c| *c != id);
            }
        }
        self.res.remove(&id);
        self.selections.retain(|_, o| o.0 != id);
        self.present.retain(|p| p.window != id);
        self.xi.retain(|p| p.window != id);
        if self.focus == id {
            self.focus = 1;
        }
        self.windows_changed();
        self.update_pointer_window();
    }
    fn restack(&mut self, id: u32, sibling: Option<u32>, mode: u8) -> XResult<()> {
        let parent = self.win(id)?.parent;
        let Ok(p) = self.win_mut(parent) else { return Ok(()) };
        p.children.retain(|c| *c != id);
        let at = match (sibling.and_then(|s| p.children.iter().position(|c| *c == s)), mode) {
            (Some(i), 0 | 2) => i + 1,
            (Some(i), _) => i,
            (None, 0 | 2 | 4) => p.children.len(),
            (None, _) => 0,
        };
        p.children.insert(at, id);
        Ok(())
    }
    fn configure_window(&mut self, r: &mut Req) -> XResult<()> {
        let id = r.u32()?;
        let m = r.u16()?;
        r.skip(2)?;
        let old = self.abs_rect(id);
        let (mut rect, mut border) = (self.win(id)?.rect, self.win(id)?.border);
        let prev = rect;
        let (mut sib, mut mode) = (None, None);
        for bit in 0..7 {
            if m & (1 << bit) == 0 {
                continue;
            }
            let v = r.u32()?;
            match bit {
                0 => rect.x = v as i16 as i32,
                1 => rect.y = v as i16 as i32,
                2 => rect.w = v as u16 as i32,
                3 => rect.h = v as u16 as i32,
                4 => border = v as u16,
                5 => sib = Some(v),
                _ => mode = Some(v as u8),
            }
        }
        if rect.w == 0 || rect.h == 0 || rect.w > MAX_DIM || rect.h > MAX_DIM {
            return err(BAD_VALUE, 0);
        }
        if id == ROOT {
            return Ok(());
        }
        if let Some(mode) = mode {
            self.restack(id, sib, mode)?;
        }
        let w = self.win_mut(id)?;
        w.rect = rect;
        w.border = border;
        let resized = (rect.w, rect.h) != (prev.w, prev.h);
        if resized {
            let bg = w.bg.unwrap_or(0);
            if let Some(s) = &w.surface {
                w.surface = Some(s.resized(rect.w, rect.h, bg));
            }
        }
        let (or, parent) = (w.override_redirect as u8, w.parent);
        let above = self.win(parent).ok().and_then(|p| {
            let i = p.children.iter().position(|c| *c == id)?;
            i.checked_sub(1).map(|i| p.children[i])
        });
        self.notify_structure(id, |to| {
            let ev = Out::event(22, 0).u32(to).u32(id).u32(above.unwrap_or(0)).i16(rect.x).i16(rect.y);
            ev.u16(rect.w as u16).u16(rect.h as u16).u16(border).u8(or)
        });
        self.present_configure(id, rect);
        if self.viewable(id) {
            self.add_damage(old);
            let a = self.abs_rect(id);
            self.add_damage(a);
            if rect.w > prev.w || rect.h > prev.h {
                self.expose(id);
            }
        }
        self.windows_changed();
        self.update_pointer_window();
        Ok(())
    }
    fn reparent(&mut self, id: u32, parent: u32, x: i32, y: i32) -> XResult<()> {
        self.win(parent)?;
        let mut p = parent;
        while p != 0 {
            if p == id {
                return err(BAD_MATCH, id);
            }
            p = self.win(p)?.parent;
        }
        let was = self.win(id)?.mapped;
        self.unmap_window(id)?;
        let old = self.win(id)?.parent;
        self.win_mut(old)?.children.retain(|c| *c != id);
        self.win_mut(parent)?.children.push(id);
        let w = self.win_mut(id)?;
        w.parent = parent;
        (w.rect.x, w.rect.y) = (x, y);
        let or = w.override_redirect as u8;
        let ev = |to: u32| Out::event(21, 0).u32(to).u32(id).u32(parent).i16(x).i16(y).u8(or);
        self.notify_structure(id, ev);
        self.notify(old, mask::SUBSTRUCTURE, &ev(old));
        if was {
            self.map_window(id)?;
        }
        Ok(())
    }

    // ---- properties and selections ---------------------------------------
    pub(crate) fn property_notify(&mut self, id: u32, atom: u32, deleted: bool) {
        let ev = Out::event(28, 0).u32(id).u32(atom).u32(self.now()).u8(deleted as u8);
        self.notify(id, mask::PROPERTY, &ev);
        if matches!(atom, 39 | 67) || self.atom_ids.get("_NET_WM_NAME") == Some(&atom) {
            self.windows_changed();
        }
    }
    fn change_property(&mut self, r: &mut Req) -> XResult<()> {
        let mode = r.data;
        let (id, atom, ty, format) = (r.u32()?, r.u32()?, r.u32()?, r.u8()?);
        r.skip(3)?;
        let n = r.u32()? as usize;
        if !matches!(format, 8 | 16 | 32) {
            return err(BAD_VALUE, format as u32);
        }
        let data = r.bytes(n.checked_mul(format as usize / 8).ok_or(XError { code: BAD_LENGTH, value: 0 })?)?;
        let w = self.win_mut(id)?;
        match (mode, w.props.get_mut(&atom)) {
            (1 | 2, Some(p)) => {
                if p.ty != ty || p.format != format {
                    return err(BAD_MATCH, atom);
                }
                let at = if mode == 1 { 0 } else { p.data.len() };
                p.data.splice(at..at, data.iter().copied());
            }
            _ => {
                w.props.insert(atom, Prop { ty, format, data: data.to_vec() });
            }
        }
        self.property_notify(id, atom, false);
        Ok(())
    }
    fn get_property(&mut self, c: usize, r: &mut Req) -> XResult<()> {
        let del = r.data != 0;
        let (id, atom, ty) = (r.u32()?, r.u32()?, r.u32()?);
        let (off, len) = (r.u32()? as usize * 4, r.u32()? as usize * 4);
        let seq = self.seq(c);
        let w = self.win_mut(id)?;
        let Some(p) = w.props.get(&atom) else {
            self.reply(c, Out::reply(0, seq).u32(0).u32(0).u32(0));
            return Ok(());
        };
        if ty != 0 && ty != p.ty {
            let o = Out::reply(p.format, seq).u32(p.ty).u32(p.data.len() as u32).u32(0);
            self.reply(c, o);
            return Ok(());
        }
        if off > p.data.len() {
            return err(BAD_VALUE, off as u32);
        }
        let end = off.saturating_add(len).min(p.data.len());
        let (v, after) = (&p.data[off..end], p.data.len() - end);
        let o = Out::reply(p.format, seq).u32(p.ty).u32(after as u32).u32((v.len() / (p.format as usize / 8)) as u32).zero(12).raw(v);
        self.reply(c, o);
        if del && after == 0 {
            self.win_mut(id)?.props.remove(&atom);
            self.property_notify(id, atom, true);
        }
        Ok(())
    }
    fn convert_selection(&mut self, r: &mut Req) -> XResult<()> {
        let (req, sel, target, prop, _t) = (r.u32()?, r.u32()?, r.u32()?, r.u32()?, r.u32()?);
        let requestor = self.win(req)?.owner;
        let time = self.now();
        match self.selections.get(&sel).copied() {
            Some((w, o)) if o != 0 => {
                let ev = Out::event(30, 0).u32(time).u32(w).u32(req).u32(sel).u32(target).u32(prop);
                self.send_event(o, &ev);
            }
            owner => {
                // Either nobody owns it, or WinOS itself offers the Android clipboard.
                let (targets, utf8, text) = (self.atom("TARGETS"), self.atom("UTF8_STRING"), self.clipboard.clone());
                let data = match owner {
                    Some(_) if target == targets => {
                        Some((4, 32, [targets, utf8, 31].iter().flat_map(|a| a.to_le_bytes()).collect::<Vec<u8>>()))
                    }
                    Some(_) if target == utf8 => Some((utf8, 8, text.into_bytes())),
                    Some(_) if target == 31 => Some((31, 8, text.chars().map(|c| if (c as u32) < 256 { c as u8 } else { b'?' }).collect())),
                    _ => None,
                };
                let out = if data.is_some() { prop } else { 0 };
                if let Some((ty, format, data)) = data {
                    self.win_mut(req)?.props.insert(prop, Prop { ty, format, data });
                    self.property_notify(req, prop, false);
                }
                let mut ev = Out::event(31, 0).u32(time).u32(req).u32(sel).u32(target).u32(out);
                ev.0[0] |= 0x80;
                self.send_event(requestor, &ev);
            }
        }
        Ok(())
    }
    fn set_selection_owner(&mut self, c: usize, r: &mut Req) -> XResult<()> {
        let (w, sel) = (r.u32()?, r.u32()?);
        let old = self.selections.remove(&sel);
        if w != 0 {
            self.win(w)?;
            self.selections.insert(sel, (w, c));
        }
        let t = self.now();
        if let Some((ow, oc)) = old.filter(|o| o.1 != 0 && o.0 != w) {
            self.send_event(oc, &Out::event(29, 0).u32(t).u32(ow).u32(sel));
        }
        if w != 0 && sel == self.atom("CLIPBOARD") {
            // Ask the new owner for text, so it can be offered to Android.
            let (utf8, p) = (self.atom("UTF8_STRING"), self.atom("WINOS_CLIPBOARD"));
            self.send_event(c, &Out::event(30, 0).u32(t).u32(w).u32(ROOT).u32(sel).u32(utf8).u32(p));
        }
        Ok(())
    }
    fn send_event_request(&mut self, r: &mut Req) -> XResult<()> {
        let propagate = r.data != 0;
        let (dst, m) = (r.u32()?, r.u32()?);
        let mut ev = Out(r.bytes(32)?.to_vec());
        ev.0[0] |= 0x80;
        let dst = match dst {
            0 => self.ptr_window,
            1 if self.focus > 1 => self.focus,
            1 => self.ptr_window,
            d => d,
        };
        let owner = self.win(dst)?.owner;
        if dst == ROOT && ev.0[0] & 0x7f == 31 {
            let p = self.atom("WINOS_CLIPBOARD");
            if let Some(p) = self.win_mut(ROOT)?.props.remove(&p) {
                self.set_clipboard_out(String::from_utf8_lossy(&p.data).into_owned());
            }
        }
        if m == 0 {
            self.send_event(owner, &ev);
            return Ok(());
        }
        let mut id = dst;
        while let Ok(w) = self.win(id) {
            if w.masks.iter().any(|x| x.1 & m != 0) {
                self.notify(id, m, &ev);
                break;
            }
            if !propagate {
                break;
            }
            id = w.parent;
        }
        Ok(())
    }

    // ---- drawing requests ------------------------------------------------
    fn gc_values(&mut self, id: u32, r: &mut Req) -> XResult<()> {
        let m = r.u32()?;
        let mut g = self.gc(id)?.clone();
        for bit in 0..23 {
            if m & (1 << bit) == 0 {
                continue;
            }
            let v = r.u32()?;
            match bit {
                0 if v > 15 => return err(BAD_VALUE, v),
                0 => g.function = v as u8,
                2 => g.fg = v,
                3 => g.bg = v,
                16 => g.exposures = v != 0,
                17 => g.clip_x = v as i16 as i32,
                18 => g.clip_y = v as i16 as i32,
                19 if v == 0 => g.clip = None,
                19 => g.clip = Some(self.bitmap_rects(v)?),
                _ => {}
            }
        }
        self.res.insert(id, Resource::Gc(g));
        Ok(())
    }
    /// Turns a clip bitmap into horizontal runs.
    fn bitmap_rects(&self, id: u32) -> XResult<Vec<Rect>> {
        let Some(Resource::Pixmap(Pixmap::Local(s))) = self.res.get(&id) else { return err(BAD_PIXMAP, id) };
        let mut v = vec![];
        for y in 0..s.h {
            let mut x = 0;
            let row = s.row(y);
            while x < s.w {
                let start = x;
                while x < s.w && row[x as usize] & 1 != 0 {
                    x += 1;
                }
                if x > start {
                    v.push(Rect::new(start, y, x - start, 1));
                }
                x += 1;
            }
        }
        Ok(v)
    }
    fn copy_area(&mut self, c: usize, op: u8, r: &mut Req) -> XResult<()> {
        let (src, dst, gc) = (r.u32()?, r.u32()?, r.u32()?);
        let (sx, sy, dx, dy, w, h) = (r.i16()?, r.i16()?, r.i16()?, r.i16()?, r.u16()? as i32, r.u16()? as i32);
        let g = self.gc(gc)?.clone();
        // Clip to the source first: size fields may describe far more than exists.
        let (sw, sh, sd) = self.geometry(src)?;
        let (_, _, dd) = self.geometry(dst)?;
        let v = Rect::new(sx, sy, w, h).intersect(&Rect::new(0, 0, sw, sh));
        if !v.is_empty() {
            let mut px = self.read_pixels(src, v)?;
            if op == 63 {
                let plane = r.u32()?;
                px.iter_mut().for_each(|p| *p = if *p & plane != 0 { g.fg } else { g.bg });
            } else if (sd == 1) != (dd == 1) {
                return err(BAD_MATCH, 0);
            }
            self.blit(dst, &g, v.offset(dx - sx, dy - sy), &px)?;
        }
        if g.exposures {
            self.send_event(c, &Out::event(14, 0).u32(dst).u16(0).u8(op));
        }
        Ok(())
    }
    fn put_image(&mut self, r: &mut Req) -> XResult<()> {
        let format = r.data;
        let (dst, gc) = (r.u32()?, r.u32()?);
        let (w, h, x, y) = (r.u16()? as i32, r.u16()? as i32, r.i16()?, r.i16()?);
        let (left, depth) = (r.u8()? as i32, r.u8()?);
        r.skip(2)?;
        let g = self.gc(gc)?.clone();
        let dd = self.geometry(dst)?.2;
        if w == 0 || h == 0 {
            return Ok(());
        }
        let px: Vec<u32> = if format == 0 || depth == 1 {
            let st = stride(w + left, 1);
            let b = r.bytes(st * h as usize)?;
            let bits = b.chunks_exact(st).flat_map(|row| unpack_bits(row, w + left).into_iter().skip(left as usize));
            if format == 0 { bits.map(|v| if v != 0 { g.fg } else { g.bg }).collect() } else { bits.collect() }
        } else if format == 2 && depth >= 24 && dd >= 24 {
            unpack32(r.bytes(w as usize * h as usize * 4)?)
        } else {
            return err(BAD_MATCH, depth as u32);
        };
        self.blit(dst, &g, Rect::new(x, y, w, h), &px)
    }
    fn get_image(&mut self, c: usize, r: &mut Req) -> XResult<()> {
        let format = r.data;
        let id = r.u32()?;
        let rect = Rect::new(r.i16()?, r.i16()?, r.u16()? as i32, r.u16()? as i32);
        let planes = r.u32()?;
        let (w, h, depth) = self.geometry(id)?;
        if format != 2 && depth != 1 {
            return err(BAD_MATCH, format as u32);
        }
        if rect.intersect(&Rect::new(0, 0, w, h)) != rect {
            return err(BAD_MATCH, id);
        }
        let px = self.read_pixels(id, rect)?;
        let visual = if self.win(id).is_ok() { VISUAL } else { 0 };
        let mut data = Vec::with_capacity(stride(rect.w, depth) * rect.h as usize);
        if depth == 1 {
            for row in px.chunks_exact(rect.w.max(1) as usize) {
                let mut line = vec![0u8; stride(rect.w, 1)];
                row.iter().enumerate().for_each(|(i, p)| line[i / 8] |= ((p & 1) as u8) << (i % 8));
                data.extend(line);
            }
        } else {
            px.iter().for_each(|p| data.extend((p & planes).to_le_bytes()));
        }
        let o = Out::reply(depth, self.seq(c)).u32(visual).zero(20).raw(&data);
        self.reply(c, o);
        Ok(())
    }
    fn create_cursor(&mut self, c: usize, r: &mut Req) -> XResult<()> {
        let (id, src, msk) = (r.u32()?, r.u32()?, r.u32()?);
        let mut color = || -> XResult<u32> { Ok((r.u16()? as u32 >> 8) << 16 | (r.u16()? as u32 >> 8) << 8 | (r.u16()? as u32 >> 8)) };
        let (fg, bg) = (color()?, color()?);
        let hot = (r.u16()? as i32, r.u16()? as i32);
        self.check_new_id(c, id)?;
        let (w, h, _) = self.geometry(src)?;
        if w > 512 || h > 512 {
            return err(BAD_ALLOC, 0);
        }
        let all = Rect::new(0, 0, w, h);
        let s = self.read_pixels(src, all)?;
        let m = if msk == 0 { vec![1; s.len()] } else { self.read_pixels(msk, all)? };
        let px = s.iter().zip(&m).map(|(s, m)| if m & 1 == 0 { 0 } else { 0xff00_0000 | if s & 1 != 0 { fg } else { bg } }).collect();
        self.res.insert(id, Resource::Cursor(Cursor { w, h, hot, px }));
        Ok(())
    }

    // ---- dispatch --------------------------------------------------------
    pub(crate) fn dispatch(&mut self, c: usize, op: u8, data: u8, body: &[u8]) -> XResult<()> {
        let r = &mut Req::new(data, body);
        let seq = self.seq(c);
        match op {
            1 => self.create_window(c, r)?,
            2 => {
                let id = r.u32()?;
                self.win(id)?;
                self.window_values(c, id, r)?;
            }
            3 => {
                let id = r.u32()?;
                let w = self.win(id)?;
                let all = w.masks.iter().fold(0, |a, m| a | m.1);
                let yours = w.masks.iter().find(|m| m.0 == c).map_or(0, |m| m.1);
                let state = if !w.mapped { 0 } else { 1 + self.viewable(id) as u8 };
                let o = Out::reply(0, seq).u32(VISUAL).u16(1 + w.input_only as u16).u8(0).u8(1).u32(!0).u32(0).u8(0).u8(1);
                let o = o.u8(state).u8(w.override_redirect as u8).u32(COLORMAP).u32(all).u32(yours).u16(w.do_not_propagate as u16).u16(0);
                self.reply(c, o);
            }
            4 => {
                let id = r.u32()?;
                self.win(id)?;
                self.destroy_window(id);
            }
            5 => {
                let id = r.u32()?;
                for k in self.win(id)?.children.clone() {
                    self.destroy_window(k);
                }
            }
            7 => {
                let (id, p, x, y) = (r.u32()?, r.u32()?, r.i16()?, r.i16()?);
                self.reparent(id, p, x, y)?;
            }
            8 => self.map_window(r.u32()?)?,
            9 => {
                let id = r.u32()?;
                for k in self.win(id)?.children.clone() {
                    self.map_window(k)?;
                }
            }
            10 => self.unmap_window(r.u32()?)?,
            11 => {
                let id = r.u32()?;
                for k in self.win(id)?.children.clone() {
                    self.unmap_window(k)?;
                }
            }
            12 => self.configure_window(r)?,
            14 => {
                let id = r.u32()?;
                let (w, h, d) = self.geometry(id)?;
                let (x, y, b) = self.win(id).map_or((0, 0, 0), |w| (w.rect.x, w.rect.y, w.border));
                self.reply(c, Out::reply(d, seq).u32(ROOT).i16(x).i16(y).u16(w as u16).u16(h as u16).u16(b));
            }
            15 => {
                let w = self.win(r.u32()?)?;
                let mut o = Out::reply(0, seq).u32(ROOT).u32(w.parent).u16(w.children.len() as u16).zero(14);
                for k in &w.children {
                    o = o.u32(*k);
                }
                self.reply(c, o);
            }
            16 => {
                let n = r.u16()? as usize;
                r.skip(2)?;
                let name = String::from_utf8_lossy(r.bytes(n)?).into_owned();
                let a = match self.atom_ids.get(&name) {
                    Some(&a) => a,
                    None if data != 0 => 0,
                    None => self.atom(&name),
                };
                self.reply(c, Out::reply(0, seq).u32(a));
            }
            17 => {
                let a = r.u32()?;
                let Some(n) = (a as usize).checked_sub(1).and_then(|i| self.atoms.get(i)) else { return err(BAD_ATOM, a) };
                let o = Out::reply(0, seq).u16(n.len() as u16).zero(22).raw(n.as_bytes());
                self.reply(c, o);
            }
            18 => self.change_property(r)?,
            19 => {
                let (id, a) = (r.u32()?, r.u32()?);
                if self.win_mut(id)?.props.remove(&a).is_some() {
                    self.property_notify(id, a, true);
                }
            }
            20 => self.get_property(c, r)?,
            21 => {
                let w = self.win(r.u32()?)?;
                let mut o = Out::reply(0, seq).u16(w.props.len() as u16).zero(22);
                for k in w.props.keys() {
                    o = o.u32(*k);
                }
                self.reply(c, o);
            }
            22 => self.set_selection_owner(c, r)?,
            23 => {
                let s = r.u32()?;
                let w = self.selections.get(&s).map_or(0, |o| o.0);
                self.reply(c, Out::reply(0, seq).u32(w));
            }
            24 => self.convert_selection(r)?,
            25 => self.send_event_request(r)?,
            26 => {
                let (window, m) = (r.u32()?, r.u16()? as u32);
                r.skip(2)?;
                let (confine, cursor) = (r.u32()?, r.u32()?);
                self.win(window)?;
                let status = if self.grab.as_ref().is_some_and(|g| g.client != c && !g.implicit) {
                    1
                } else if !self.viewable(window) {
                    3
                } else {
                    self.grab = Some(Grab { client: c, window, mask: m, owner_events: data != 0, implicit: false, cursor, confine });
                    let p = self.ptr;
                    self.move_pointer(p.0, p.1);
                    0
                };
                self.reply(c, Out::reply(status, seq));
            }
            27 if self.grab.as_ref().is_some_and(|g| g.client == c) => {
                self.grab = None;
                self.update_pointer_window();
            }
            30 => {
                let cursor = r.u32()?;
                r.skip(4)?;
                let m = r.u16()? as u32;
                if let Some(g) = self.grab.as_mut().filter(|g| g.client == c) {
                    (g.cursor, g.mask) = (cursor, m);
                }
            }
            31 => self.reply(c, Out::reply(0, seq)),
            38 => {
                let id = r.u32()?;
                let a = self.abs_rect(id);
                self.win(id)?;
                let (x, y) = self.ptr;
                let child = self.win(id)?.children.iter().rev().copied().find(|k| {
                    self.win(*k).is_ok_and(|w| w.mapped && w.rect.offset(a.x, a.y).contains(x, y))
                });
                let o = Out::reply(1, seq).u32(ROOT).u32(child.unwrap_or(0)).i16(x).i16(y).i16(x - a.x).i16(y - a.y).u16(self.state_mask());
                self.reply(c, o);
            }
            39 => self.reply(c, Out::reply(0, seq).u32(0)),
            40 => {
                let (s, d, x, y) = (r.u32()?, r.u32()?, r.i16()?, r.i16()?);
                self.win(s)?;
                self.win(d)?;
                let (a, b) = (self.abs_rect(s), self.abs_rect(d));
                let (sx, sy) = (x + a.x, y + a.y);
                let child = self.win(d)?.children.iter().rev().copied().find(|k| {
                    self.win(*k).is_ok_and(|w| w.mapped && w.rect.offset(b.x, b.y).contains(sx, sy))
                });
                self.reply(c, Out::reply(1, seq).u32(child.unwrap_or(0)).i16(sx - b.x).i16(sy - b.y));
            }
            41 => {
                let (src, dst) = (r.u32()?, r.u32()?);
                let s = Rect::new(r.i16()?, r.i16()?, r.u16()? as i32, r.u16()? as i32);
                let (dx, dy) = (r.i16()?, r.i16()?);
                let p = self.ptr;
                if src != 0 {
                    let a = self.abs_rect(src);
                    let full = Rect::new(s.x, s.y, if s.w == 0 { a.w } else { s.w }, if s.h == 0 { a.h } else { s.h });
                    if !full.offset(a.x, a.y).contains(p.0, p.1) {
                        return Ok(());
                    }
                }
                let (x, y) = if dst == 0 { (p.0 + dx, p.1 + dy) } else { (self.abs_rect(dst).x + dx, self.abs_rect(dst).y + dy) };
                self.move_pointer(x, y);
                self.add_damage(Rect::new(x, y, 1, 1));
            }
            42 => {
                let id = r.u32()?;
                if id > 1 && !self.viewable(id) {
                    self.win(id)?;
                    return err(BAD_MATCH, id);
                }
                self.set_focus(id);
            }
            43 => {
                let f = self.focus;
                self.reply(c, Out::reply(1, seq).u32(f));
            }
            44 => {
                let mut b = [0u8; 32];
                (0..256).filter(|k| self.keys_down[*k]).for_each(|k| b[k / 8] |= 1 << (k % 8));
                let mut o = Out::reply(0, seq).raw(&b);
                o = o.pad4();
                self.reply(c, o);
            }
            45 | 78 | 94 => {
                // Fonts, colormaps and glyph cursors: accepted, drawn client-side by Wine.
                let id = r.u32()?;
                if op == 94 {
                    self.check_new_id(c, id)?;
                }
                self.res.entry(id).or_insert(Resource::Inert);
            }
            46 | 54 | 60 | 79 | 95 => {
                let id = r.u32()?;
                if id & !ID_MASK == Self::id_base(c) && self.win(id).is_err() {
                    self.res.remove(&id);
                }
            }
            49 | 50 | 52 => self.reply(c, Out::reply(0, seq)),
            53 => {
                let (id, _d, w, h) = (r.u32()?, r.u32()?, r.u16()? as i32, r.u16()? as i32);
                self.check_new_id(c, id)?;
                if w == 0 || h == 0 || w > MAX_DIM || h > MAX_DIM || !matches!(data, 1 | 24 | 32) {
                    return err(BAD_VALUE, data as u32);
                }
                self.res.insert(id, Resource::Pixmap(Pixmap::Local(Surface::new(w, h, data))));
            }
            55 => {
                let (id, d) = (r.u32()?, r.u32()?);
                self.check_new_id(c, id)?;
                self.geometry(d)?;
                let g = Gc { function: 3, fg: 0, bg: 1, exposures: true, clip: None, clip_x: 0, clip_y: 0 };
                self.res.insert(id, Resource::Gc(g));
                self.gc_values(id, r)?;
            }
            56 => {
                let id = r.u32()?;
                self.gc_values(id, r)?;
            }
            57 => {
                let (s, d) = (r.u32()?, r.u32()?);
                let g = self.gc(s)?.clone();
                self.gc(d)?;
                self.res.insert(d, Resource::Gc(g));
            }
            59 => {
                let (id, x, y) = (r.u32()?, r.i16()?, r.i16()?);
                let mut v = vec![];
                while r.left() >= 8 {
                    v.push(Rect::new(r.i16()?, r.i16()?, r.u16()? as i32, r.u16()? as i32));
                }
                match self.res.get_mut(&id) {
                    Some(Resource::Gc(g)) => (g.clip, g.clip_x, g.clip_y) = (Some(v), x, y),
                    _ => return err(BAD_GC, id),
                }
            }
            61 => {
                let id = r.u32()?;
                let (x, y, w, h) = (r.i16()?, r.i16()?, r.u16()? as i32, r.u16()? as i32);
                let win = self.win(id)?;
                let area = Rect::new(x, y, if w == 0 { win.rect.w - x } else { w }, if h == 0 { win.rect.h - y } else { h });
                if let Some(bg) = win.bg {
                    self.draw(id, area, |s| {
                        s.fill(area, bg, 3);
                    })?;
                }
                if data != 0 {
                    self.expose(id);
                }
            }
            62 | 63 => self.copy_area(c, op, r)?,
            64..=67 | 69 | 70 => {
                let (d, gc) = (r.u32()?, r.u32()?);
                let g = self.gc(gc)?.clone();
                match op {
                    70 => {
                        let mut v = vec![];
                        while r.left() >= 8 {
                            v.push(Rect::new(r.i16()?, r.i16()?, r.u16()? as i32, r.u16()? as i32));
                        }
                        self.fill_rects(d, &g, &v)?;
                    }
                    _ => self.stroke(d, &g, op, data, r)?,
                }
            }
            72 => self.put_image(r)?,
            73 => self.get_image(c, r)?,
            84 => {
                r.skip(4)?;
                let (cr, cg, cb) = (r.u16()?, r.u16()?, r.u16()?);
                let p = (cr as u32 >> 8) << 16 | (cg as u32 >> 8) << 8 | cb as u32 >> 8;
                self.reply(c, Out::reply(0, seq).u16(cr).u16(cg).u16(cb).u16(0).u32(p));
            }
            91 => {
                r.skip(4)?;
                let mut o = Out::reply(0, seq).u16((r.left() / 4) as u16).zero(22);
                while r.left() >= 4 {
                    let p = r.u32()?;
                    for s in [16, 8, 0] {
                        o = o.u16((p >> s & 0xff) as u16 * 257);
                    }
                    o = o.u16(0);
                }
                self.reply(c, o);
            }
            93 => self.create_cursor(c, r)?,
            97 => self.reply(c, Out::reply(0, seq).u16(32).u16(32)),
            98 => {
                let n = r.u16()? as usize;
                r.skip(2)?;
                let (maj, ev, er) = crate::ext::lookup(r.bytes(n)?).unwrap_or((0, 0, 0));
                self.reply(c, Out::reply(0, seq).u8((maj != 0) as u8).u8(maj).u8(ev).u8(er));
            }
            99 => {
                let mut o = Out::reply(crate::ext::TABLE.len() as u8, seq).zero(24);
                for e in crate::ext::TABLE {
                    o = o.u8(e.0.len() as u8).raw(e.0.as_bytes());
                }
                self.reply(c, o);
            }
            101 => {
                let (first, n) = (r.u8()?, r.u8()?);
                let mut o = Out::reply(2, seq).zero(24);
                for k in first as u16..first as u16 + n as u16 {
                    let e = keys::KEYMAP.iter().find(|m| m.0 as u16 == k).map(|m| (m.1, m.2));
                    let e = e.or_else(|| self.spare.iter().find(|s| s.0 as u16 == k).map(|s| (s.1, s.1))).unwrap_or((0, 0));
                    o = o.u32(e.0).u32(e.1);
                }
                self.reply(c, o);
            }
            103 => self.reply(c, Out::reply(1, seq).u32(0).u8(0).u8(50).u16(400).u16(100)),
            106 => self.reply(c, Out::reply(0, seq).u16(2).u16(1).u16(4)),
            108 => self.reply(c, Out::reply(0, seq).u16(0).u16(0).u8(0).u8(0)),
            110 => self.reply(c, Out::reply(0, seq)),
            116 | 118 => self.reply(c, Out::reply(0, seq)),
            117 => self.reply(c, Out::reply(7, seq).zero(24).raw(&[1, 2, 3, 4, 5, 6, 7])),
            119 => {
                let o = Out::reply(2, seq).zero(24);
                self.reply(c, o.raw(&keys::MODIFIERS.concat()));
            }
            // Requests without a reply and without a visible effect here: save sets, key and button
            // grabs, allow-events, server grabs, dashes, text, bell, pointer control, close-down mode.
            6 | 13 | 27..=29 | 32..=37 | 48 | 51 | 58 | 68 | 71 | 74..=77 | 80..=83 | 88..=90 | 96 | 100 | 102 | 104 | 105 | 107
            | 109 | 111..=115 | 127 => {}
            128.. => self.dispatch_ext(c, op, data, r)?,
            _ => return err(BAD_REQUEST, op as u32),
        }
        Ok(())
    }
    /// Points, lines, segments, rectangles outlines and filled polygons.
    fn stroke(&mut self, d: u32, g: &Gc, op: u8, mode: u8, r: &mut Req) -> XResult<()> {
        if op == 69 {
            r.skip(4)?;
        }
        let mut lines: Vec<((i32, i32), (i32, i32))> = vec![];
        if op == 67 {
            while r.left() >= 8 {
                let (x, y, w, h) = (r.i16()?, r.i16()?, r.u16()? as i32, r.u16()? as i32);
                lines.extend([((x, y), (x + w, y)), ((x + w, y), (x + w, y + h)), ((x + w, y + h), (x, y + h)), ((x, y + h), (x, y))]);
            }
        } else if op == 66 {
            while r.left() >= 8 {
                lines.push(((r.i16()?, r.i16()?), (r.i16()?, r.i16()?)));
            }
        } else {
            let mut last: Option<(i32, i32)> = None;
            while r.left() >= 4 {
                let (mut x, mut y) = (r.i16()?, r.i16()?);
                if let Some(l) = last.filter(|_| mode == 1) {
                    (x, y) = (x + l.0, y + l.1);
                }
                match (op, last) {
                    (64, _) => lines.push(((x, y), (x, y))),
                    (_, Some(l)) => lines.push((l, (x, y))),
                    _ => {}
                }
                last = Some((x, y));
            }
        }
        let area = lines.iter().fold(Rect::default(), |a, ((x0, y0), (x1, y1))| {
            a.union(&Rect::new(*x0.min(x1), *y0.min(y1), (x1 - x0).abs() + 1, (y1 - y0).abs() + 1))
        });
        let (clips, f, fg) = (Self::clips(g), g.function, g.fg);
        self.draw(d, area, |s| {
            // Outlines are drawn on a scratch copy when clipped, then copied through each clip rectangle.
            let v = area.intersect(&s.bounds());
            if v.is_empty() {
                return;
            }
            if clips.len() == 1 && clips[0].intersect(&v) == v {
                lines.iter().for_each(|(a, b)| s.line(*a, *b, fg, f));
                return;
            }
            let mut t = Surface::new(v.w, v.h, 1);
            lines.iter().for_each(|(a, b)| t.line((a.0 - v.x, a.1 - v.y), (b.0 - v.x, b.1 - v.y), 1, 3));
            for y in 0..v.h {
                for x in 0..v.w {
                    if t.row(y)[x as usize] != 0 && clips.iter().any(|c| c.contains(x + v.x, y + v.y)) {
                        let p = &mut s.row_mut(y + v.y)[(x + v.x) as usize];
                        *p = rop(f, fg, *p) & 0xff_ffff;
                    }
                }
            }
        })
    }
}
