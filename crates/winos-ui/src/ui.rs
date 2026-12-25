//! Immediate-mode toolkit and the WinOS design system: tokens, input handling and components.
use crate::canvas::*;
use crate::text::{Text, Weight};
use std::collections::HashMap;
use Weight::{Regular, Semibold};

/// Colour tokens. Every component reads its colours from here.
#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color,
    pub nav: Color,
    pub card: Color,
    pub border: Color,
    pub text: Color,
    pub text2: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub soft: Color,
    pub hover: Color,
    pub field: Color,
    pub ok: Color,
    pub warn: Color,
    pub bad: Color,
    pub popup: Color,
}
pub const LIGHT: Palette = Palette {
    dark: false,
    bg: rgb(0xf3f5f5),
    nav: rgb(0xeaeeee),
    card: rgb(0xffffff),
    border: Color(16, 40, 40, 24),
    text: rgb(0x16201f),
    text2: rgb(0x566463),
    accent: rgb(0x0b6b64),
    on_accent: rgb(0xffffff),
    soft: rgb(0xd9ebe8),
    hover: Color(16, 40, 40, 14),
    field: rgb(0xffffff),
    ok: rgb(0x1f7a3d),
    warn: rgb(0x9a5b00),
    bad: rgb(0xb3261e),
    popup: rgb(0xffffff),
};
pub const DARK: Palette = Palette {
    dark: true,
    bg: rgb(0x151b1c),
    nav: rgb(0x101516),
    card: rgb(0x1f2728),
    border: Color(255, 255, 255, 22),
    text: rgb(0xeef3f2),
    text2: rgb(0xa3b1af),
    accent: rgb(0x62d2c5),
    on_accent: rgb(0x06302c),
    soft: rgb(0x1d3f3c),
    hover: Color(255, 255, 255, 16),
    field: rgb(0x182021),
    ok: rgb(0x7bd694),
    warn: rgb(0xf2bd6b),
    bad: rgb(0xffa39b),
    popup: rgb(0x283233),
};
/// Corner radii and type sizes in dp.
pub const RADIUS: f32 = 8.0;
pub const T_TITLE: f32 = 26.0;
pub const T_HEAD: f32 = 17.0;
pub const T_BODY: f32 = 14.5;
pub const T_SMALL: f32 = 12.5;
pub const GAP: f32 = 12.0;

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Down(f32, f32),
    Move(f32, f32),
    Up(f32, f32),
    Cancel,
    Wheel(f32, f32, f32),
    Text(String),
    Backspace,
    Enter,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Secondary,
    Subtle,
    Danger,
}
#[derive(Default, Clone, Copy)]
struct Scroll {
    off: f32,
    vel: f32,
    max: f32,
}
struct Popup {
    id: u64,
    at: R,
    items: Vec<(String, bool)>,
}
struct Toast {
    text: String,
    ok: bool,
    left: f32,
}

pub struct Ui {
    pub cv: Canvas,
    pub text: Text,
    pub th: Palette,
    /// Pixels per dp.
    pub s: f32,
    /// False while something modal covers the current layer.
    pub enabled: bool,
    ptr: (f32, f32),
    start: Option<(f32, f32)>,
    drag: bool,
    delta: (f32, f32),
    click: Option<(f32, f32)>,
    wheel: f32,
    typed: Vec<Event>,
    focus: Option<u64>,
    focus_seen: bool,
    scrolls: HashMap<u64, Scroll>,
    popup: Option<Popup>,
    picked: Option<(u64, usize)>,
    toasts: Vec<Toast>,
    pub time: f32,
    dt: f32,
    /// Another frame is needed soon.
    pub busy: bool,
    /// Requests for the soft keyboard: `Some(true)` show, `Some(false)` hide.
    pub keyboard: Option<bool>,
}
pub fn id(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

impl Ui {
    pub fn new(w: i32, h: i32, s: f32) -> Self {
        Self {
            cv: Canvas::new(w, h),
            text: Text::default(),
            th: LIGHT,
            s,
            enabled: true,
            ptr: (-1.0, -1.0),
            start: None,
            drag: false,
            delta: (0.0, 0.0),
            click: None,
            wheel: 0.0,
            typed: vec![],
            focus: None,
            focus_seen: false,
            scrolls: HashMap::new(),
            popup: None,
            picked: None,
            toasts: vec![],
            time: 0.0,
            dt: 0.0,
            busy: false,
            keyboard: None,
        }
    }
    pub fn resize(&mut self, w: i32, h: i32, s: f32) {
        self.cv = Canvas::new(w, h);
        self.s = s;
    }
    pub fn size(&self) -> (f32, f32) {
        (self.cv.w as f32 / self.s, self.cv.h as f32 / self.s)
    }
    pub fn begin(&mut self, events: &[Event], dt: f32) {
        (self.click, self.wheel, self.delta, self.busy) = (None, 0.0, (0.0, 0.0), false);
        self.dt = dt.min(0.1);
        self.time += self.dt;
        self.enabled = self.popup.is_none();
        self.focus_seen = false;
        for e in events {
            match e {
                Event::Down(x, y) => (self.start, self.ptr, self.drag) = (Some((*x, *y)), (*x, *y), false),
                Event::Move(x, y) => {
                    if let Some(s) = self.start {
                        if !self.drag && (x - s.0).hypot(y - s.1) > 9.0 {
                            self.drag = true;
                            self.ptr = (*x, *y);
                        }
                        if self.drag {
                            self.delta.0 += x - self.ptr.0;
                            self.delta.1 += y - self.ptr.1;
                        }
                    }
                    self.ptr = (*x, *y);
                }
                Event::Up(x, y) => {
                    if !self.drag && self.start.is_some() {
                        self.click = self.start;
                    }
                    self.ptr = (*x, *y);
                    self.start = None;
                }
                Event::Cancel => (self.start, self.drag) = (None, false),
                Event::Wheel(x, y, d) => (self.ptr, self.wheel) = ((*x, *y), self.wheel + d),
                t => self.typed.push(t.clone()),
            }
        }
    }
    /// Draws popups and toasts, which sit above everything else.
    pub fn end(&mut self) {
        self.draw_popup();
        self.draw_toasts();
        self.typed.clear();
        if self.focus.is_some() && !self.focus_seen {
            self.blur();
        }
        if self.click.is_some() || self.start.is_some() || self.picked.is_some() {
            self.busy = true;
        }
    }
    pub fn blur(&mut self) {
        if self.focus.take().is_some() {
            self.keyboard = Some(false);
        }
    }
    pub fn dragging(&self) -> bool {
        self.drag
    }
    /// Closes an open menu. Returns whether there was one.
    pub fn close_popup(&mut self) -> bool {
        self.popup.take().is_some()
    }
    pub fn toast(&mut self, text: impl Into<String>, ok: bool) {
        self.toasts.push(Toast { text: text.into(), ok, left: 4.0 });
        self.busy = true;
    }

    // ---- drawing in dp ---------------------------------------------------
    pub fn clip_dp(&self) -> R {
        self.cv.clip().scaled(1.0 / self.s)
    }
    pub fn visible(&self, a: R) -> bool {
        let c = self.clip_dp().intersect(&a);
        c.w > 0.0 && c.h > 0.0
    }
    pub fn fill(&mut self, a: R, rad: f32, c: Color) {
        self.cv.fill(a.scaled(self.s), rad * self.s, c);
    }
    pub fn stroke(&mut self, a: R, rad: f32, c: Color) {
        self.cv.stroke(a.scaled(self.s), rad * self.s, (1.0 * self.s).max(1.0), c);
    }
    pub fn label(&mut self, s: &str, x: f32, baseline: f32, size: f32, w: Weight, c: Color) -> f32 {
        let k = self.s;
        self.text.draw(&mut self.cv, s, x * k, baseline * k, size * k, w, c) / k
    }
    pub fn label_fit(&mut self, s: &str, x: f32, baseline: f32, size: f32, w: Weight, c: Color, max: f32) -> f32 {
        let t = self.text.fit(s, size * self.s, w, max * self.s);
        self.label(&t, x, baseline, size, w, c)
    }
    pub fn width(&mut self, s: &str, size: f32, w: Weight) -> f32 {
        self.text.width(s, size * self.s, w) / self.s
    }
    pub fn label_center(&mut self, s: &str, a: R, size: f32, w: Weight, c: Color) {
        let t = self.text.fit(s, size * self.s, w, a.w * self.s);
        let tw = self.width(&t, size, w);
        self.label(&t, a.x + (a.w - tw) / 2.0, a.y + a.h / 2.0 + size * 0.36, size, w, c);
    }
    /// Wrapped paragraph; returns the height used.
    pub fn para(&mut self, s: &str, x: f32, y: f32, width: f32, size: f32, c: Color) -> f32 {
        let lines = self.text.wrap(s, size * self.s, Regular, width * self.s);
        let lh = size * 1.45;
        for (i, l) in lines.iter().enumerate() {
            if self.visible(r(x, y + i as f32 * lh, width, lh)) {
                self.label(l, x, y + i as f32 * lh + size * 1.05, size, Regular, c);
            }
        }
        lines.len() as f32 * lh
    }
    pub fn para_height(&mut self, s: &str, width: f32, size: f32) -> f32 {
        self.text.wrap(s, size * self.s, Regular, width * self.s).len() as f32 * size * 1.45
    }
    pub fn icon(&mut self, name: &str, filled: bool, x: f32, y: f32, size: f32, c: Color) {
        let k = self.s;
        self.text.icon(&mut self.cv, name, filled, x * k, y * k, size * k, c);
    }
    pub fn image(&mut self, i: &Image, a: R, rad: f32) {
        self.cv.image(i, a.scaled(self.s), rad * self.s);
    }

    // ---- interaction -----------------------------------------------------
    /// True once when `a` was tapped. Consumes the tap, so inner controls are asked first.
    pub fn tap(&mut self, a: R) -> bool {
        let hit = self.enabled && self.click.is_some_and(|(x, y)| a.contains(x, y) && self.clip_dp().contains(x, y));
        if hit {
            self.click = None;
            self.busy = true;
        }
        hit
    }
    pub fn held(&self, a: R) -> bool {
        self.enabled && !self.drag && self.start.is_some_and(|(x, y)| a.contains(x, y) && self.clip_dp().contains(x, y))
    }
    /// Starts a scroll area; returns the content's y offset. Pair with [`Ui::end_scroll`].
    pub fn begin_scroll(&mut self, key: &str, a: R) -> f32 {
        let mut s = self.scrolls.get(&id(key)).copied().unwrap_or_default();
        let mine = self.enabled && self.start.is_some_and(|(x, y)| a.contains(x, y));
        if mine && self.drag {
            s.off -= self.delta.1;
            s.vel = s.vel * 0.4 + -self.delta.1 / self.dt.max(0.004) * 0.6;
        } else if mine {
            s.vel = 0.0;
        } else if s.vel.abs() > 8.0 {
            s.off += s.vel * self.dt;
            s.vel *= (-3.2 * self.dt).exp();
            self.busy = true;
        }
        if self.enabled && a.contains(self.ptr.0, self.ptr.1) {
            s.off -= self.wheel * 60.0;
        }
        let lim = s.off.clamp(0.0, s.max);
        if lim != s.off {
            (s.off, s.vel) = (lim, 0.0);
        }
        self.scrolls.insert(id(key), s);
        self.cv.push_clip(a.scaled(self.s));
        a.y - s.off
    }
    /// `bottom` is the y where the content ended.
    pub fn end_scroll(&mut self, key: &str, a: R, bottom: f32) {
        self.cv.pop_clip();
        let s = self.scrolls.entry(id(key)).or_default();
        let max = (bottom - (a.y - s.off) - a.h).max(0.0);
        if (max - s.max).abs() > 0.5 {
            self.busy |= s.off > max;
        }
        s.max = max;
        if max > 0.0 {
            let k = a.h / (a.h + max);
            let bar = r(a.right() - 4.0, a.y + s.off * k, 3.0, (a.h * k).max(24.0));
            let c = self.th.text2.a(90);
            self.fill(bar, 1.5, c);
        }
    }
    pub fn scroll_top(&mut self, key: &str) {
        self.scrolls.remove(&id(key));
    }

    // ---- components ------------------------------------------------------
    pub fn card(&mut self, a: R) {
        if !self.visible(a.inset(-8.0)) {
            return;
        }
        if !self.th.dark {
            self.cv.shadow(a.scaled(self.s), RADIUS * self.s, 5.0 * self.s, 1.0 * self.s, Color(10, 40, 38, 16));
        }
        self.fill(a, RADIUS, self.th.card);
        self.stroke(a, RADIUS, self.th.border);
    }
    /// Card that reacts to a tap.
    pub fn tap_card(&mut self, a: R) -> bool {
        let (hit, held) = (self.tap(a), self.held(a));
        self.card(a);
        if held {
            self.fill(a, RADIUS, self.th.hover);
        }
        hit
    }
    pub fn button_width(&mut self, icon: &str, text: &str) -> f32 {
        self.width(text, T_BODY, Semibold) + 32.0 + if icon.is_empty() { 0.0 } else { 26.0 }
    }
    pub fn button(&mut self, a: R, icon: &str, text: &str, kind: Kind) -> bool {
        self.button_on(a, icon, text, kind, true)
    }
    pub fn button_on(&mut self, a: R, icon: &str, text: &str, kind: Kind, on: bool) -> bool {
        let (hit, held) = (on && self.tap(a), on && self.held(a));
        if !self.visible(a) {
            return hit;
        }
        let t = self.th;
        let (bg, fg) = match kind {
            Kind::Primary => (Some(t.accent), t.on_accent),
            Kind::Secondary => (Some(t.card), t.text),
            Kind::Subtle => (None, t.accent),
            Kind::Danger => (Some(t.card), t.bad),
        };
        let fade = |c: Color| if on { c } else { c.a((c.3 as u32 * 110 / 255) as u8) };
        if let Some(b) = bg {
            self.fill(a, 6.0, fade(b));
            if kind != Kind::Primary {
                self.stroke(a, 6.0, t.border);
            }
        }
        if held {
            self.fill(a, 6.0, if kind == Kind::Primary { Color(0, 0, 0, 40) } else { t.hover });
        }
        let ic = if icon.is_empty() { 0.0 } else { 26.0 };
        let shown = self.text.fit(text, T_BODY * self.s, Semibold, (a.w - ic - 12.0).max(0.0) * self.s);
        let tw = self.width(&shown, T_BODY, Semibold);
        let x = a.x + (a.w - tw - ic) / 2.0;
        if !icon.is_empty() {
            self.icon(icon, false, x, a.y + (a.h - 20.0) / 2.0, 20.0, fade(fg));
        }
        self.label(&shown, x + ic, a.y + a.h / 2.0 + T_BODY * 0.36, T_BODY, Semibold, fade(fg));
        hit
    }
    pub fn icon_button(&mut self, a: R, icon: &str, filled: bool, c: Color) -> bool {
        let (hit, held) = (self.tap(a), self.held(a));
        if held {
            self.fill(a, 6.0, self.th.hover);
        }
        self.icon(icon, filled, a.x + (a.w - 20.0) / 2.0, a.y + (a.h - 20.0) / 2.0, 20.0, c);
        hit
    }
    pub fn toggle(&mut self, x: f32, cy: f32, on: bool) {
        let t = self.th;
        let a = r(x, cy - 11.0, 42.0, 22.0);
        if on {
            self.fill(a, 11.0, t.accent);
            self.fill(r(a.x + 23.0, a.y + 4.0, 14.0, 14.0), 7.0, t.on_accent);
        } else {
            self.stroke(a, 11.0, t.text2);
            self.fill(r(a.x + 5.0, a.y + 5.0, 12.0, 12.0), 6.0, t.text2);
        }
    }
    pub fn progress(&mut self, a: R, v: f32) {
        self.fill(a, a.h / 2.0, self.th.hover);
        let w = (a.w * v.clamp(0.0, 1.0)).max(a.h);
        self.fill(r(a.x, a.y, w, a.h), a.h / 2.0, self.th.accent);
    }
    pub fn spinner(&mut self, cx: f32, cy: f32, rad: f32) {
        self.busy = true;
        for i in 0..8 {
            let t = i as f32 / 8.0;
            let an = (self.time * 0.9 + t) * std::f32::consts::TAU;
            let d = rad * 0.16;
            self.fill(r(cx + an.cos() * rad - d, cy + an.sin() * rad - d, d * 2.0, d * 2.0), d, self.th.accent.a((40.0 + 215.0 * t) as u8));
        }
    }
    pub fn chip(&mut self, x: f32, y: f32, text: &str, c: Color) -> f32 {
        let w = self.width(text, T_SMALL, Semibold) + 16.0;
        self.fill(r(x, y, w, 22.0), 11.0, c.a(if self.th.dark { 46 } else { 30 }));
        self.label(text, x + 8.0, y + 15.5, T_SMALL, Semibold, c);
        w
    }
    /// Button that opens a menu. Returns the chosen index.
    pub fn menu_button(&mut self, key: &str, a: R, icon: &str, items: &[(String, bool)]) -> Option<usize> {
        let c = self.th.text2;
        if self.icon_button(a, icon, false, c) {
            self.popup = Some(Popup { id: id(key), at: a, items: items.to_vec() });
            self.busy = true;
        }
        self.take_pick(key)
    }
    fn take_pick(&mut self, key: &str) -> Option<usize> {
        let i = id(key);
        self.picked.take_if(|p| p.0 == i).map(|p| p.1)
    }
    pub fn dropdown(&mut self, key: &str, a: R, items: &[&str], sel: usize) -> Option<usize> {
        let (hit, held) = (self.tap(a), self.held(a));
        if hit {
            self.popup = Some(Popup { id: id(key), at: a, items: items.iter().enumerate().map(|(i, s)| (s.to_string(), i == sel)).collect() });
        }
        let t = self.th;
        self.fill(a, 6.0, t.field);
        self.stroke(a, 6.0, t.border);
        if held {
            self.fill(a, 6.0, t.hover);
        }
        self.label_fit(items.get(sel).unwrap_or(&""), a.x + 12.0, a.y + a.h / 2.0 + 5.0, T_BODY, Regular, t.text, a.w - 40.0);
        self.icon("down", false, a.right() - 26.0, a.y + (a.h - 16.0) / 2.0, 16.0, t.text2);
        self.take_pick(key)
    }
    fn draw_popup(&mut self) {
        let Some(p) = self.popup.take() else { return };
        self.enabled = true;
        let (sw, sh) = self.size();
        let t = self.th;
        let mut w = p.at.w.max(140.0);
        for i in &p.items {
            w = w.max(self.width(&i.0, T_BODY, Regular) + 48.0);
        }
        let w = w.min(sw - 16.0);
        let row = 42.0;
        let h = (p.items.len() as f32 * row + 8.0).min(sh - 32.0);
        let x = (p.at.right() - w).clamp(8.0, (sw - w - 8.0).max(8.0));
        let y = if p.at.bottom() + h + 8.0 < sh { p.at.bottom() + 4.0 } else { (p.at.y - h - 4.0).max(16.0) };
        let a = r(x, y, w, h);
        self.cv.shadow(a.scaled(self.s), RADIUS * self.s, 18.0 * self.s, 6.0 * self.s, Color(0, 0, 0, 90));
        self.fill(a, RADIUS, t.popup);
        self.stroke(a, RADIUS, t.border);
        let key = format!("popup{}", p.id);
        let inner = a.inset(4.0);
        let mut cy = self.begin_scroll(&key, inner);
        let mut done = false;
        for (i, (s, sel)) in p.items.iter().enumerate() {
            let ir = r(inner.x, cy, inner.w, row);
            if self.held(ir) || *sel {
                self.fill(ir.inset(1.0), 5.0, if *sel { t.soft } else { t.hover });
            }
            self.label_fit(s, ir.x + 14.0, ir.y + 26.0, T_BODY, Regular, t.text, ir.w - 24.0);
            if self.tap(ir) {
                self.picked = Some((p.id, i));
                done = true;
            }
            cy += row;
        }
        self.end_scroll(&key, inner, cy);
        // A tap anywhere else closes the menu.
        if self.click.take().is_some() || done {
            self.busy = true;
            return;
        }
        self.popup = Some(p);
    }
    /// Single-line input. Returns true when the text changed.
    pub fn text_field(&mut self, key: &str, a: R, v: &mut String, hint: &str) -> bool {
        let i = id(key);
        if self.tap(a) {
            self.focus = Some(i);
            self.keyboard = Some(true);
        } else if self.focus == Some(i) && self.enabled && self.click.is_some_and(|(x, y)| !a.contains(x, y)) {
            self.blur();
        }
        let on = self.focus == Some(i);
        let mut changed = false;
        if on {
            self.focus_seen = true;
            for e in std::mem::take(&mut self.typed) {
                match e {
                    Event::Text(s) => {
                        let room = 400usize.saturating_sub(v.chars().count());
                        v.extend(s.chars().filter(|c| !c.is_control()).take(room));
                        changed = true;
                    }
                    Event::Backspace => changed |= v.pop().is_some(),
                    Event::Enter => self.blur(),
                    _ => {}
                }
            }
        }
        let t = self.th;
        self.fill(a, 6.0, t.field);
        self.stroke(a, 6.0, if on { t.accent } else { t.border });
        if on {
            self.fill(r(a.x + 4.0, a.bottom() - 2.0, a.w - 8.0, 2.0), 1.0, t.accent);
        }
        self.cv.push_clip(a.inset(4.0).scaled(self.s));
        let base = a.y + a.h / 2.0 + 5.0;
        if v.is_empty() && !on {
            self.label(hint, a.x + 12.0, base, T_BODY, Regular, t.text2);
        } else {
            let w = self.width(v, T_BODY, Regular);
            // Long text keeps its end, where typing happens, in view.
            let x = if on { a.x + 12.0 - (w - a.w + 28.0).max(0.0) } else { a.x + 12.0 };
            self.label(v, x, base, T_BODY, Regular, t.text);
            if on {
                self.busy = true;
                if self.time % 1.1 < 0.6 {
                    self.fill(r(x + w + 1.0, base - 14.0, 1.5, 18.0), 0.0, t.accent);
                }
            }
        }
        self.cv.pop_clip();
        changed
    }
    /// Horizontal slider with steps. Returns the new value while dragging or tapping.
    pub fn slider(&mut self, a: R, v: u32, min: u32, max: u32, step: u32) -> Option<u32> {
        let hot = r(a.x - 8.0, a.y - 6.0, a.w + 16.0, a.h + 12.0);
        let grab = self.enabled && self.start.is_some_and(|(x, y)| hot.contains(x, y) && self.clip_dp().contains(x, y));
        let x = if grab { Some(self.ptr.0) } else { self.click.map(|c| c.0).filter(|_| self.tap(hot)) };
        if grab {
            // The slider owns this drag; the page must not scroll with it.
            self.delta = (0.0, 0.0);
        }
        let new = x.map(|x| {
            let f = ((x - a.x) / a.w).clamp(0.0, 1.0);
            min + ((f * (max - min) as f32 / step as f32).round() as u32) * step
        });
        let f = (new.unwrap_or(v).clamp(min, max) - min) as f32 / (max - min) as f32;
        let cy = a.y + a.h / 2.0;
        let t = self.th;
        self.fill(r(a.x, cy - 2.0, a.w, 4.0), 2.0, t.text2.a(90));
        self.fill(r(a.x, cy - 2.0, a.w * f, 4.0), 2.0, t.accent);
        self.fill(r(a.x + a.w * f - 9.0, cy - 9.0, 18.0, 18.0), 9.0, t.card);
        self.stroke(r(a.x + a.w * f - 9.0, cy - 9.0, 18.0, 18.0), 9.0, t.border);
        self.fill(r(a.x + a.w * f - 5.0, cy - 5.0, 10.0, 10.0), 5.0, t.accent);
        new.filter(|n| *n != v)
    }
    /// Tab strip; returns the tapped tab.
    pub fn tabs(&mut self, x: f32, y: f32, width: f32, items: &[&str], sel: usize) -> Option<usize> {
        let mut hit = None;
        let mut cx = x;
        let t = self.th;
        let natural: f32 = items.iter().map(|s| self.width(s, T_BODY, Semibold) + 24.0).sum();
        let k = (width / natural).min(1.0);
        for (i, s) in items.iter().enumerate() {
            let w = (self.width(s, T_BODY, Semibold) + 24.0) * k;
            let a = r(cx, y, w, 38.0);
            if self.tap(a) {
                hit = Some(i);
            }
            let on = i == sel;
            let label = self.text.fit(s, T_BODY * self.s, Semibold, (w - 6.0) * self.s);
            self.label_center(&label, a, T_BODY, if on { Semibold } else { Regular }, if on { t.text } else { t.text2 });
            if on {
                self.fill(r(cx + w / 2.0 - 10.0, y + 34.0, 20.0, 3.0), 1.5, t.accent);
            }
            cx += w;
        }
        hit
    }
    /// Settings row: icon, title and description on the left. Returns the area for a control on the right.
    pub fn row(&mut self, x: f32, y: f32, w: f32, icon: &str, title: &str, sub: &str, control: f32) -> (R, f32) {
        let stacked = control > 140.0 && w < 420.0;
        let tw = w - 60.0 - if stacked { 12.0 } else { control + 24.0 };
        let sh = if sub.is_empty() { 0.0 } else { self.para_height(sub, tw, T_SMALL) };
        let text_h = 20.0 + sh;
        let h = (text_h + 24.0).max(58.0) + if stacked { 46.0 } else { 0.0 };
        let a = r(x, y, w, h);
        self.card(a);
        if self.visible(a) {
            let t = self.th;
            let body = if stacked { h - 46.0 } else { h };
            let ty = y + (body - text_h) / 2.0;
            self.icon(icon, false, x + 18.0, y + (body - 22.0) / 2.0, 22.0, t.accent);
            self.label_fit(title, x + 56.0, ty + 15.0, T_BODY, Regular, t.text, tw);
            if !sub.is_empty() {
                self.para(sub, x + 56.0, ty + 20.0, tw, T_SMALL, t.text2);
            }
        }
        let c = if stacked { r(x + 56.0, y + h - 48.0, w - 72.0, 36.0) } else { r(a.right() - control - 16.0, y + (h - 36.0) / 2.0, control, 36.0) };
        (c, h + 6.0)
    }
    pub fn toggle_row(&mut self, x: f32, y: f32, w: f32, icon: &str, title: &str, sub: &str, v: &mut bool) -> f32 {
        let (c, h) = self.row(x, y, w, icon, title, sub, 42.0);
        self.toggle(c.x, c.y + c.h / 2.0, *v);
        if self.tap(r(x, y, w, h - 6.0)) {
            *v = !*v;
        }
        h
    }
    /// Dimmed backdrop with a centred panel. Returns the panel's content area.
    pub fn dialog(&mut self, title: &str, w: f32, body_h: f32) -> R {
        let (sw, sh) = self.size();
        self.enabled = self.popup.is_none();
        self.fill(r(0.0, 0.0, sw, sh), 0.0, Color(0, 0, 0, 110));
        let w = w.min(sw - 32.0);
        let h = (body_h + 68.0).min(sh - 32.0);
        let a = r((sw - w) / 2.0, (sh - h) / 2.0, w, h);
        self.cv.shadow(a.scaled(self.s), 10.0 * self.s, 24.0 * self.s, 8.0 * self.s, Color(0, 0, 0, 90));
        self.fill(a, 10.0, self.th.popup);
        self.stroke(a, 10.0, self.th.border);
        self.label_fit(title, a.x + 24.0, a.y + 38.0, 19.0, Semibold, self.th.text, w - 48.0);
        r(a.x + 24.0, a.y + 54.0, w - 48.0, h - 68.0)
    }
    fn draw_toasts(&mut self) {
        let (sw, sh) = self.size();
        let mut y = sh - 84.0;
        for i in (0..self.toasts.len()).rev() {
            self.toasts[i].left -= self.dt;
            let (text, ok, left) = (self.toasts[i].text.clone(), self.toasts[i].ok, self.toasts[i].left);
            let w = (sw - 32.0).min(440.0);
            let h = self.para_height(&text, w - 60.0, T_BODY) + 22.0;
            y -= h + 8.0;
            let a = r((sw - w) / 2.0, y, w, h);
            let t = self.th;
            self.cv.shadow(a.scaled(self.s), RADIUS * self.s, 12.0 * self.s, 4.0 * self.s, Color(0, 0, 0, 70));
            self.fill(a, RADIUS, t.popup);
            self.stroke(a, RADIUS, t.border);
            self.icon(if ok { "check" } else { "error" }, true, a.x + 16.0, a.y + 12.0, 20.0, if ok { t.ok } else { t.bad });
            self.para(&text, a.x + 46.0, a.y + 11.0, w - 60.0, T_BODY, t.text);
            if left <= 0.0 {
                self.toasts.remove(i);
            }
            self.busy = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ui() -> Ui {
        Ui::new(400, 400, 1.0)
    }
    #[test]
    fn tap_needs_press_and_release_without_drag() {
        let mut u = ui();
        let b = r(10.0, 10.0, 100.0, 40.0);
        u.begin(&[Event::Down(20.0, 20.0), Event::Up(22.0, 20.0)], 0.016);
        assert!(u.tap(b));
        assert!(!u.tap(b), "a tap is consumed once");
        u.begin(&[Event::Down(20.0, 20.0), Event::Move(20.0, 60.0), Event::Up(20.0, 20.0)], 0.016);
        assert!(!u.tap(b));
        u.begin(&[Event::Down(20.0, 20.0), Event::Up(20.0, 20.0)], 0.016);
        u.enabled = false;
        assert!(!u.tap(b), "covered layers do not react");
    }
    #[test]
    fn scrolling_is_limited_to_the_content() {
        let mut u = ui();
        let a = r(0.0, 0.0, 400.0, 100.0);
        u.begin(&[], 0.016);
        let y = u.begin_scroll("s", a);
        u.end_scroll("s", a, y + 250.0);
        u.begin(&[Event::Down(50.0, 90.0), Event::Move(50.0, 70.0), Event::Move(50.0, -900.0)], 0.016);
        assert_eq!(u.begin_scroll("s", a), -150.0);
        u.end_scroll("s", a, -150.0 + 250.0);
    }
    #[test]
    fn field_edits_text_when_focused() {
        let mut u = ui();
        let a = r(0.0, 0.0, 200.0, 40.0);
        let mut v = String::from("ab");
        u.begin(&[Event::Text("x".into())], 0.016);
        u.text_field("f", a, &mut v, "");
        u.end();
        assert_eq!(v, "ab");
        u.begin(&[Event::Down(5.0, 5.0), Event::Up(5.0, 5.0)], 0.016);
        u.text_field("f", a, &mut v, "");
        u.end();
        assert_eq!(u.keyboard, Some(true));
        u.begin(&[Event::Backspace, Event::Text("é\n".into())], 0.016);
        assert!(u.text_field("f", a, &mut v, ""));
        assert_eq!(v, "aé");
    }
}
