//! Immediate-mode toolkit and the WinOS design system: tokens, input handling and components.
use crate::canvas::*;
use crate::text::{Text, Weight};
use std::collections::HashMap;
use Weight::{Regular, Semibold};

/// Colour tokens. Every component reads its colours from here.
#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    /// Window backdrop, tinted at the top.
    pub bg_top: Color,
    pub bg: Color,
    /// Tint of translucent bars, menus and dialogs. Alpha applies where the backdrop is blurred.
    pub acrylic: Color,
    pub nav: Color,
    pub card: Color,
    /// Recessed areas: the footer of a dialog, the track of a segmented control.
    pub inset: Color,
    pub border: Color,
    /// Lower edge of controls, which makes them look slightly raised.
    pub edge: Color,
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
    bg_top: rgb(0xe3edf8),
    bg: rgb(0xf3f3f4),
    acrylic: Color(246, 248, 251, 196),
    nav: rgb(0xeef2f7),
    card: rgb(0xfdfdfe),
    inset: rgb(0xeff0f2),
    border: Color(0, 0, 0, 20),
    edge: Color(0, 0, 0, 44),
    text: rgb(0x1b1b1c),
    text2: rgb(0x5a5c60),
    accent: rgb(0x005fb8),
    on_accent: rgb(0xffffff),
    soft: rgb(0xdbe9f7),
    hover: Color(0, 0, 0, 12),
    field: rgb(0xffffff),
    ok: rgb(0x0f7b0f),
    warn: rgb(0x9a5b00),
    bad: rgb(0xc02b1c),
    popup: rgb(0xfafbfc),
};
pub const DARK: Palette = Palette {
    dark: true,
    bg_top: rgb(0x1a2532),
    bg: rgb(0x1f1f21),
    acrylic: Color(34, 37, 43, 196),
    nav: rgb(0x20242b),
    card: rgb(0x2b2c2f),
    inset: rgb(0x222326),
    border: Color(255, 255, 255, 20),
    edge: Color(255, 255, 255, 30),
    text: rgb(0xf7f7f8),
    text2: rgb(0xb9bcc2),
    accent: rgb(0x60cdff),
    on_accent: rgb(0x00243a),
    soft: rgb(0x263c4e),
    hover: Color(255, 255, 255, 16),
    field: rgb(0x26272a),
    ok: rgb(0x6ccb5f),
    warn: rgb(0xf5c35b),
    bad: rgb(0xff99a4),
    popup: rgb(0x2a2c31),
};
/// Two-colour tiles behind section icons.
pub const TILES: [[Color; 2]; 8] = [
    [rgb(0x2b8be6), rgb(0x0a56ab)],
    [rgb(0x8a6be0), rgb(0x5836ad)],
    [rgb(0x17a596), rgb(0x0a6a68)],
    [rgb(0xe8853a), rgb(0xb24f12)],
    [rgb(0x45a84b), rgb(0x23702f)],
    [rgb(0xd95c8c), rgb(0x9a2f5f)],
    [rgb(0x6f7f93), rgb(0x475263)],
    [rgb(0xdba428), rgb(0x97650a)],
];
/// Corner radii in dp: controls, cards, windows that float above the page.
pub const R_CTRL: f32 = 6.0;
pub const RADIUS: f32 = 8.0;
pub const R_OVER: f32 = 10.0;
/// Type scale in dp.
pub const T_TITLE: f32 = 27.0;
pub const T_SUB: f32 = 19.0;
pub const T_HEAD: f32 = 16.5;
pub const T_BODY: f32 = 14.5;
pub const T_SMALL: f32 = 12.5;
pub const T_CAP: f32 = 11.5;
/// Spacing in dp: between cards, between rows of one group, control height.
pub const GAP: f32 = 12.0;
pub const GAP_ROW: f32 = 4.0;
pub const H_CTRL: f32 = 38.0;
/// Icon sizes in dp.
pub const I_S: f32 = 18.0;
pub const I_M: f32 = 22.0;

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
    /// Full name of what the menu belongs to.
    title: String,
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
    /// Owner of the running drag, if it is not the page below the finger.
    grabbed: Option<u64>,
    /// When the finger went down, whether that was in this frame, and whether the touch already opened a menu.
    down_at: f32,
    pressed: bool,
    long: bool,
    delta: (f32, f32),
    click: Option<(f32, f32)>,
    wheel: f32,
    typed: Vec<Event>,
    focus: Option<u64>,
    focus_seen: bool,
    /// Frames in which the page scrolls to the focused field.
    reveal: u8,
    /// Scroll areas around what is drawn now.
    stack: Vec<u64>,
    scrolls: HashMap<u64, Scroll>,
    popup: Option<Popup>,
    picked: Option<(u64, usize)>,
    toasts: Vec<Toast>,
    /// Animated values: current value and the frame that last used it.
    anims: HashMap<u64, (f32, u32)>,
    frame: u32,
    /// Areas that belong to something drawn later, on top of the current layer.
    mask: Vec<R>,
    /// Height kept free for the taskbar when messages are placed.
    pub bottom: f32,
    /// Height of the system bars at the top and at the bottom, where the soft keyboard counts. Dialogs stay between them.
    pub bars: (f32, f32),
    /// Pages leave out their heading, because the title bar has it and the display is low.
    pub compact: bool,
    /// Blur is on while frames are quick; slow devices get plain surfaces.
    pub glass: bool,
    began: Option<std::time::Instant>,
    cost: f32,
    pub time: f32,
    dt: f32,
    /// Another frame is needed soon.
    pub busy: bool,
    /// Requests for the soft keyboard: `Some(true)` show, `Some(false)` hide.
    pub keyboard: Option<bool>,
    /// What the last frame offered for tapping, and the texts and icons it drew.
    #[cfg(test)]
    pub hits: Vec<R>,
    #[cfg(test)]
    pub marks: Vec<(String, R)>,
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
            grabbed: None,
            down_at: 0.0,
            pressed: false,
            long: false,
            delta: (0.0, 0.0),
            click: None,
            wheel: 0.0,
            typed: vec![],
            focus: None,
            focus_seen: false,
            reveal: 0,
            stack: vec![],
            scrolls: HashMap::new(),
            popup: None,
            picked: None,
            toasts: vec![],
            anims: HashMap::new(),
            frame: 0,
            mask: vec![],
            bottom: 62.0,
            bars: (0.0, 0.0),
            compact: false,
            glass: true,
            began: None,
            cost: 0.0,
            time: 0.0,
            dt: 0.0,
            busy: false,
            keyboard: None,
            #[cfg(test)]
            hits: vec![],
            #[cfg(test)]
            marks: vec![],
        }
    }
    pub fn resize(&mut self, w: i32, h: i32, s: f32) {
        self.cv = Canvas::new(w, h);
        self.s = s;
        (self.glass, self.cost) = (true, 0.0);
        // Positions of the old display mean nothing on the new one. The keyboard and the text stay.
        (self.start, self.drag, self.grabbed, self.popup, self.reveal) = (None, false, None, None, 4);
    }
    pub fn size(&self) -> (f32, f32) {
        (self.cv.w as f32 / self.s, self.cv.h as f32 / self.s)
    }
    pub fn begin(&mut self, events: &[Event], dt: f32) {
        (self.click, self.wheel, self.delta, self.busy) = (None, 0.0, (0.0, 0.0), false);
        #[cfg(test)]
        {
            self.hits.clear();
            self.marks.clear();
        }
        self.dt = dt.min(0.1);
        self.time += self.dt;
        self.frame += 1;
        self.mask.clear();
        self.began = Some(std::time::Instant::now());
        let now = self.frame;
        self.anims.retain(|_, a| a.1 + 2 > now);
        self.enabled = self.popup.is_none();
        self.focus_seen = false;
        self.pressed = false;
        self.stack.clear();
        self.reveal = self.reveal.saturating_sub(1);
        for e in events {
            match e {
                Event::Down(x, y) => {
                    (self.start, self.ptr, self.drag) = (Some((*x, *y)), (*x, *y), false);
                    (self.grabbed, self.down_at, self.pressed, self.long) = (None, self.time, true, false);
                }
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
                    if !self.drag && !self.long && self.start.is_some() {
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
        // A device that needs long for a frame gets opaque surfaces instead of blurred ones.
        // One long frame, such as the first one that computes the wallpaper, does not count for more.
        let ms = self.began.take().map_or(0.0, |b| b.elapsed().as_secs_f32() * 1000.0).min(40.0);
        self.cost = self.cost * 0.9 + ms * 0.1;
        if self.cost > 14.0 {
            self.glass = false;
        }
        self.typed.clear();
        if self.focus.is_some() && !self.focus_seen {
            self.blur();
        }
        if self.click.is_some() || self.start.is_some() || self.picked.is_some() || self.reveal > 0 {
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
        #[cfg(test)]
        self.mark(s, r(x, baseline - size, 1.0, size));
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
    /// Name below a desktop icon: white with a dark outline, on at most two lines.
    pub fn desk_label(&mut self, s: &str, a: R) {
        let mut lines = self.text.wrap(s, T_SMALL * self.s, Regular, a.w * self.s);
        if lines.len() > 2 {
            let rest = lines.split_off(1).join(" ");
            lines.push(rest);
        }
        for (i, l) in lines.iter().enumerate() {
            let at = r(a.x, a.y + i as f32 * 15.5, a.w, 16.0);
            for (dx, dy, c) in [(0.0, 1.4, 70), (0.9, 0.9, 80), (-0.9, 0.9, 80), (0.0, 0.8, 120)] {
                self.label_center(l, r(at.x + dx, at.y + dy, at.w, at.h), T_SMALL, Regular, Color(0, 10, 30, c));
            }
            self.label_center(l, at, T_SMALL, Regular, rgb(0xffffff));
        }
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
        #[cfg(test)]
        self.mark(&format!("#{name}"), r(x, y, size, size));
        self.text.icon(&mut self.cv, name, filled, x * k, y * k, size * k, c);
    }
    pub fn image(&mut self, i: &Image, a: R, rad: f32) {
        self.cv.image(i, a.scaled(self.s), rad * self.s);
    }

    /// Square with a colour gradient and a white icon.
    pub fn tile(&mut self, icon: &str, color: usize, a: R) {
        if !self.visible(a) {
            return;
        }
        let [from, to] = TILES[color % TILES.len()];
        self.cv.gradient(a.scaled(self.s), a.w * 0.24 * self.s, from, to);
        let i = a.w * 0.58;
        self.icon(icon, true, a.x + (a.w - i) / 2.0, a.y + (a.h - i) / 2.0, i, rgb(0xffffff));
    }
    /// Icon of a section. Files get a folder, everything else a coloured tile.
    pub fn section_icon(&mut self, icon: &str, a: R) {
        if icon != "folder" {
            let color = [("apps", 0), ("add", 3), ("runtime", 2), ("settings", 6), ("pulse", 4)].iter().find(|c| c.0 == icon).map_or(1, |c| c.1);
            return self.tile(icon, color, a);
        }
        let (s, w, h) = (self.s, a.w, a.h);
        self.fill(r(a.x + w * 0.04, a.y + h * 0.12, w * 0.44, h * 0.3), w * 0.08, rgb(0xd08a12));
        self.fill(r(a.x + w * 0.04, a.y + h * 0.2, w * 0.92, h * 0.6), w * 0.09, rgb(0xe09c1c));
        self.fill(r(a.x + w * 0.12, a.y + h * 0.26, w * 0.76, h * 0.3), w * 0.04, rgb(0xfdf6e3));
        self.cv.gradient(r(a.x + w * 0.04, a.y + h * 0.36, w * 0.92, h * 0.52).scaled(s), w * 0.09 * s, rgb(0xffd866), rgb(0xf2ac24));
    }
    /// Surface that floats above the page: shadow, blurred or plain fill, thin border.
    pub fn glass_panel(&mut self, a: R, rad: f32, shadow: bool) {
        if shadow {
            self.cv.shadow(a.scaled(self.s), rad * self.s, 20.0 * self.s, 7.0 * self.s, Color(0, 0, 0, if self.th.dark { 130 } else { 60 }));
        }
        if self.glass {
            self.glass_fill(a, rad);
        } else {
            self.fill(a, rad, self.th.popup);
        }
        self.stroke(a, rad, self.th.border);
    }
    /// Panel that lies directly on the wallpaper, so it can stay translucent without blur.
    pub fn wall_panel(&mut self, a: R) {
        self.cv.shadow(a.scaled(self.s), R_OVER * self.s, 12.0 * self.s, 4.0 * self.s, Color(0, 10, 30, 70));
        self.glass_fill(a, R_OVER);
        self.stroke(a, R_OVER, self.th.border);
    }
    pub fn glass_fill(&mut self, a: R, rad: f32) {
        if self.glass {
            self.cv.acrylic(a.scaled(self.s), rad * self.s, self.th.acrylic, (7.0 * self.s) as i32);
        } else {
            self.fill(a, rad, self.th.popup.a(236));
        }
    }
    /// Moves a value towards `target`. A value that was not used in the last frame starts at `from`.
    pub fn ease_from(&mut self, key: &str, from: f32, target: f32) -> f32 {
        let (k, f) = (id(key), self.frame);
        let v = self.anims.get(&k).map_or(from, |a| a.0);
        let n = v + (target - v) * (1.0 - (-18.0 * self.dt).exp());
        let n = if (n - target).abs() < 0.01 { target } else { n };
        self.busy |= n != target;
        self.anims.insert(k, (n, f));
        n
    }
    pub fn ease(&mut self, key: &str, target: f32) -> f32 {
        self.ease_from(key, target, target)
    }

    // ---- interaction -----------------------------------------------------
    /// Reserves areas for layers that are drawn later. An empty list ends the reservation.
    pub fn set_mask(&mut self, a: &[R]) {
        self.mask = a.to_vec();
    }
    fn free(&self, x: f32, y: f32) -> bool {
        !self.mask.iter().any(|m| m.contains(x, y))
    }
    /// Movement of a drag that began in `a`. The owner of the area gets it until the finger leaves the display, not the page.
    pub fn grab(&mut self, key: &str, a: R) -> Option<(f32, f32)> {
        let k = id(key);
        if self.enabled && self.drag && self.grabbed.is_none() && self.start.is_some_and(|(x, y)| a.contains(x, y) && self.free(x, y)) {
            self.grabbed = Some(k);
        }
        (self.drag && self.start.is_some() && self.grabbed == Some(k)).then(|| std::mem::take(&mut self.delta))
    }
    /// Gives the running touch to one owner, so nothing scrolls below it.
    pub fn capture(&mut self, key: &str) {
        self.grabbed = Some(id(key));
        self.delta = (0.0, 0.0);
    }
    /// Where the finger is, and whether it still touches.
    pub fn finger(&self) -> ((f32, f32), bool) {
        (self.ptr, self.start.is_some())
    }
    /// Where a finger went down in this frame.
    pub fn press(&self) -> Option<(f32, f32)> {
        self.start.filter(|_| self.pressed)
    }
    /// True once when a finger rests on `a`. The touch no longer counts as a tap then.
    pub fn long_press(&mut self, a: R) -> bool {
        let hit = !self.long && self.held(a) && self.time - self.down_at > 0.45;
        self.long |= hit;
        hit
    }
    /// Whether a tap is waiting for a control.
    pub fn clicked(&self) -> bool {
        self.click.is_some()
    }
    /// Scrolls to the focused field again, for example because the keyboard changed its height.
    pub fn show_focus(&mut self) {
        self.reveal = 6;
    }
    /// Gives a text field the keyboard.
    pub fn focus(&mut self, key: &str) {
        (self.focus, self.keyboard) = (Some(id(key)), Some(true));
        self.busy = true;
    }
    /// True once when `a` was tapped. Consumes the tap, so inner controls are asked first.
    pub fn tap(&mut self, a: R) -> bool {
        #[cfg(test)]
        self.offer(a);
        let hit = self.enabled && self.click.is_some_and(|(x, y)| a.contains(x, y) && self.free(x, y) && self.clip_dp().contains(x, y));
        if hit {
            self.click = None;
            self.busy = true;
        }
        hit
    }
    #[cfg(test)]
    fn offer(&mut self, a: R) {
        let v = a.intersect(&self.clip_dp());
        let (x, y) = v.center();
        if self.enabled && v.w > 2.0 && v.h > 2.0 && self.free(x, y) {
            self.hits.push(v);
        }
    }
    #[cfg(test)]
    fn mark(&mut self, s: &str, a: R) {
        if self.visible(a) {
            self.marks.push((s.into(), a));
        }
    }
    #[cfg(test)]
    pub fn state(&self) -> (Option<u64>, Option<Vec<String>>, Vec<String>) {
        (self.focus, self.popup.as_ref().map(|p| p.items.iter().map(|i| i.0.clone()).collect()), self.toasts.iter().map(|t| t.text.clone()).collect())
    }
    /// Whether this frame's tap lies in `a`. Leaves the tap for the control that owns the area.
    pub fn touches(&self, a: R) -> bool {
        self.click.is_some_and(|(x, y)| a.contains(x, y))
    }
    pub fn held(&self, a: R) -> bool {
        self.enabled && !self.drag && self.start.is_some_and(|(x, y)| a.contains(x, y) && self.free(x, y) && self.clip_dp().contains(x, y))
    }
    /// Starts a scroll area; returns the content's y offset. Pair with [`Ui::end_scroll`].
    pub fn begin_scroll(&mut self, key: &str, a: R) -> f32 {
        let mut s = self.scrolls.get(&id(key)).copied().unwrap_or_default();
        let mine = self.enabled && self.grabbed.is_none() && self.start.is_some_and(|(x, y)| a.contains(x, y) && self.free(x, y));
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
        self.stack.push(id(key));
        self.cv.push_clip(a.scaled(self.s));
        a.y - s.off
    }
    /// `bottom` is the y where the content ended.
    pub fn end_scroll(&mut self, key: &str, a: R, bottom: f32) {
        self.cv.pop_clip();
        self.stack.pop();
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
    /// Moves a scroll area, for a drag near its edge.
    pub fn nudge(&mut self, key: &str, by: f32) {
        if let Some(s) = self.scrolls.get_mut(&id(key)) {
            s.off = (s.off + by).clamp(0.0, s.max);
        }
        self.busy = true;
    }
    pub fn scroll_top(&mut self, key: &str) {
        self.scrolls.remove(&id(key));
    }

    // ---- components ------------------------------------------------------
    pub fn card(&mut self, a: R) {
        if !self.visible(a.inset(-6.0)) {
            return;
        }
        if !self.th.dark {
            self.cv.shadow(a.scaled(self.s), RADIUS * self.s, 4.0 * self.s, 1.0 * self.s, Color(20, 40, 70, 14));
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
    /// Raised surface of buttons and drop-down lists.
    fn control(&mut self, a: R, bg: Color, border: Color, edge: Color) {
        self.fill(a, R_CTRL, bg);
        self.stroke(a, R_CTRL, border);
        self.fill(r(a.x + R_CTRL, a.bottom() - 1.0, a.w - 2.0 * R_CTRL, 1.0), 0.0, edge);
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
        let fade = |c: Color| if on { c } else { c.a((c.3 as u32 * 110 / 255) as u8) };
        let fg = match kind {
            Kind::Primary => {
                self.control(a, fade(t.accent), Color(255, 255, 255, 20), Color(0, 0, 0, if on { 70 } else { 20 }));
                t.on_accent
            }
            Kind::Danger => {
                self.control(a, fade(if t.dark { rgb(0xff99a4) } else { t.bad }), Color(255, 255, 255, 20), Color(0, 0, 0, 60));
                if t.dark {
                    rgb(0x3d0a10)
                } else {
                    rgb(0xffffff)
                }
            }
            Kind::Secondary => {
                self.control(a, if t.dark { rgb(0x34363a) } else { t.field }, t.border, t.edge);
                t.text
            }
            Kind::Subtle => t.accent,
        };
        if held {
            let solid = matches!(kind, Kind::Primary | Kind::Danger);
            self.fill(a, R_CTRL, if solid { Color(255, 255, 255, 46) } else { t.hover });
        }
        // A narrow button keeps its text rather than its icon.
        let icon = if self.width(text, T_BODY, Semibold) + 38.0 > a.w { "" } else { icon };
        let ic = if icon.is_empty() { 0.0 } else { 26.0 };
        let shown = self.text.fit(text, T_BODY * self.s, Semibold, (a.w - ic - 12.0).max(0.0) * self.s);
        let tw = self.width(&shown, T_BODY, Semibold);
        let x = a.x + (a.w - tw - ic) / 2.0;
        if !icon.is_empty() {
            self.icon(icon, kind == Kind::Primary, x, a.y + (a.h - I_S) / 2.0, I_S, fade(fg));
        }
        self.label(&shown, x + ic, a.y + a.h / 2.0 + T_BODY * 0.36, T_BODY, Semibold, fade(fg));
        hit
    }
    pub fn icon_button(&mut self, a: R, icon: &str, filled: bool, c: Color) -> bool {
        let (hit, held) = (self.tap(a), self.held(a));
        if held {
            self.fill(a, R_CTRL, self.th.hover);
        }
        self.icon(icon, filled, a.x + (a.w - 20.0) / 2.0, a.y + (a.h - 20.0) / 2.0, 20.0, c);
        hit
    }
    /// Switch, 40 by 20 dp. `key` names it, so the knob can slide.
    pub fn toggle(&mut self, key: &str, x: f32, cy: f32, on: bool) {
        let t = self.th;
        let v = self.ease(&format!("toggle-{key}"), on as u8 as f32);
        let a = r(x, cy - 10.0, 40.0, 20.0);
        self.fill(a, 10.0, if t.dark { t.field } else { rgb(0xf6f6f7) }.mix(t.accent, v));
        self.stroke(a, 10.0, t.text2.mix(t.accent, v));
        let d = 12.0 + 2.0 * v;
        self.fill(r(a.x + 10.0 + 20.0 * v - d / 2.0, cy - d / 2.0, d, d), d / 2.0, t.text2.mix(t.on_accent, v));
    }
    pub fn progress(&mut self, a: R, v: f32) {
        let v = self.ease("progress", v.clamp(0.0, 1.0));
        self.fill(a, a.h / 2.0, self.th.text2.a(60));
        let w = (a.w * v).max(a.h);
        self.fill(r(a.x, a.y, w, a.h), a.h / 2.0, self.th.accent);
    }
    /// Ring that turns while something is working.
    pub fn spinner(&mut self, cx: f32, cy: f32, rad: f32) {
        self.busy = true;
        let k = self.s;
        let swing = (self.time * 2.2).sin() * 0.5 + 0.5;
        self.cv.arc(cx * k, cy * k, rad * k, rad * 0.24 * k, self.time * 4.6, 0.6 + 3.6 * swing, self.th.accent);
    }
    /// Small rounded label with a status dot. Returns its width.
    pub fn status_pill(&mut self, x: f32, y: f32, text: &str, c: Color) -> f32 {
        let w = self.width(text, T_SMALL, Semibold) + 32.0;
        self.fill(r(x, y, w, 24.0), 12.0, c.a(if self.th.dark { 40 } else { 26 }));
        self.fill(r(x + 10.0, y + 8.0, 8.0, 8.0), 4.0, c);
        self.label(text, x + 23.0, y + 16.5, T_SMALL, Semibold, c);
        w
    }
    /// Coloured bar with an icon and a text. Returns its height.
    pub fn info_bar(&mut self, x: f32, y: f32, w: f32, icon: &str, c: Color, text: &str) -> f32 {
        let h = (self.para_height(text, w - 64.0, T_BODY) + 24.0).max(46.0);
        let a = r(x, y, w, h);
        self.fill(a, RADIUS, self.th.card.mix(c.a(255), if self.th.dark { 0.16 } else { 0.10 }));
        self.stroke(a, RADIUS, c.a(70));
        self.icon(icon, true, x + 16.0, y + 13.0, 20.0, c);
        self.para(text, x + 48.0, y + 12.0, w - 64.0, T_BODY, self.th.text);
        h
    }
    /// Button that opens a menu. Returns the chosen index.
    pub fn menu_button(&mut self, key: &str, a: R, icon: &str, items: &[(String, bool)]) -> Option<usize> {
        let c = self.th.text2;
        if self.icon_button(a, icon, false, c) {
            self.open_menu(key, a, "", items.to_vec());
        }
        self.take_pick(key)
    }
    /// Opens a menu beside `at`. [`Ui::take_pick`] with the same key returns the choice in a later frame.
    pub fn open_menu(&mut self, key: &str, at: R, title: &str, items: Vec<(String, bool)>) {
        self.popup = Some(Popup { id: id(key), at, title: title.into(), items });
        self.busy = true;
    }
    pub fn take_pick(&mut self, key: &str) -> Option<usize> {
        let i = id(key);
        self.picked.take_if(|p| p.0 == i).map(|p| p.1)
    }
    pub fn dropdown(&mut self, key: &str, a: R, items: &[&str], sel: usize) -> Option<usize> {
        let (hit, held) = (self.tap(a), self.held(a));
        if hit {
            self.open_menu(key, a, "", items.iter().enumerate().map(|(i, s)| (s.to_string(), i == sel)).collect());
        }
        let t = self.th;
        self.control(a, if t.dark { rgb(0x34363a) } else { t.field }, t.border, t.edge);
        if held {
            self.fill(a, R_CTRL, t.hover);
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
        if !p.title.is_empty() {
            // The heading shows the full name of what was pressed when it fits the display.
            w = w.max(self.width(&p.title, T_SMALL, Semibold) + 38.0);
        }
        let w = w.min(sw - 16.0);
        let row = 40.0;
        let head = if p.title.is_empty() { 0.0 } else { 32.0 };
        // Between the system bars, below its button if there is room, else above it.
        let (top, end) = (self.bars.0 + 8.0, sh - self.bars.1.min(sh * 0.5) - 8.0);
        let h = (p.items.len() as f32 * row + 8.0 + head).min(end - top);
        let x = (p.at.right() - w).clamp(8.0, (sw - w - 8.0).max(8.0));
        let y = if p.at.bottom() + h + 4.0 <= end { p.at.bottom() + 4.0 } else { (p.at.y - h - 4.0).max(top).min(end - h) };
        let a = r(x, y, w, h);
        self.glass_panel(a, RADIUS, true);
        if head > 0.0 {
            self.label_fit(&p.title, a.x + 18.0, a.y + 23.0, T_SMALL, Semibold, t.text2, w - 32.0);
            self.fill(r(a.x, a.y + head, w, 1.0), 0.0, t.border);
        }
        let key = format!("popup{}", p.id);
        let inner = r(a.x + 4.0, a.y + 4.0 + head, w - 8.0, h - 8.0 - head);
        let mut cy = self.begin_scroll(&key, inner);
        let mut done = false;
        for (i, (s, sel)) in p.items.iter().enumerate() {
            let ir = r(inner.x, cy, inner.w, row);
            if self.held(ir) || *sel {
                self.fill(ir.inset(1.0), R_CTRL, t.hover);
            }
            if *sel {
                self.fill(r(ir.x + 1.0, ir.y + row / 2.0 - 8.0, 3.0, 16.0), 1.5, t.accent);
            }
            self.label_fit(s, ir.x + 14.0, ir.y + 25.0, T_BODY, Regular, t.text, ir.w - 24.0);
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
        self.text_input(key, a, 12.0, 12.0, v, hint)
    }
    /// Text field whose text keeps `lead` and `tail` dp free at its ends.
    fn text_input(&mut self, key: &str, a: R, lead: f32, tail: f32, v: &mut String, hint: &str) -> bool {
        let i = id(key);
        if self.tap(a) {
            self.focus = Some(i);
            self.keyboard = Some(true);
            self.reveal = 4;
        } else if self.focus == Some(i) && self.enabled && self.click.is_some_and(|(x, y)| !a.contains(x, y)) {
            self.blur();
        }
        let on = self.focus == Some(i);
        let mut changed = false;
        if on {
            self.focus_seen = true;
            // The keyboard makes the page smaller; the field must not end up below its edge.
            if let (true, Some(k)) = (self.reveal > 0, self.stack.last()) {
                let c = self.clip_dp();
                let by = (a.bottom() + 6.0 - c.bottom()).max(0.0).min((a.y - c.y).max(0.0)) - (c.y + 6.0 - a.y).max(0.0);
                if by.abs() > 0.5 {
                    self.scrolls.entry(*k).or_default().off += by;
                }
            }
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
        self.fill(a, R_CTRL, t.field);
        self.stroke(a, R_CTRL, t.border);
        let line = self.ease(&format!("focus-{key}"), on as u8 as f32);
        self.fill(r(a.x + 4.0, a.bottom() - 1.0 - line, a.w - 8.0, 1.0 + line), 0.5, t.text2.a(150).mix(t.accent, line));
        self.cv.push_clip(r(a.x + lead - 6.0, a.y + 4.0, a.w - lead - tail + 12.0, a.h - 8.0).scaled(self.s));
        let base = a.y + a.h / 2.0 + 5.0;
        if v.is_empty() && !on {
            self.label_fit(hint, a.x + lead, base, T_BODY, Regular, t.text2, a.w - lead - tail);
        } else {
            let w = self.width(v, T_BODY, Regular);
            // Long text keeps its end, where typing happens, in view.
            let x = a.x + lead - if on { (w - a.w + lead + tail + 4.0).max(0.0) } else { 0.0 };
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
    /// Text field for searching, with an icon and a button that empties it.
    pub fn search_field(&mut self, key: &str, a: R, v: &mut String, hint: &str) -> bool {
        let clear = !v.is_empty() && self.tap(r(a.right() - 42.0, a.y, 42.0, a.h));
        if clear {
            v.clear();
        }
        let t = self.th;
        self.text_input(key, a, 42.0, 42.0, v, hint);
        self.icon("search", false, a.x + 13.0, a.y + (a.h - I_S) / 2.0, I_S, t.text2);
        if !v.is_empty() {
            self.icon("close", false, a.right() - 30.0, a.y + (a.h - 16.0) / 2.0, 16.0, t.text2);
        }
        clear
    }
    /// Horizontal slider with steps. Returns the new value while dragging or tapping.
    pub fn slider(&mut self, a: R, v: u32, min: u32, max: u32, step: u32) -> Option<u32> {
        let hot = r(a.x - 8.0, a.y - 6.0, a.w + 16.0, a.h + 12.0);
        #[cfg(test)]
        self.offer(hot);
        let grab = self.enabled && self.start.is_some_and(|(x, y)| hot.contains(x, y) && self.free(x, y) && self.clip_dp().contains(x, y));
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
        let d = 5.0 + 1.5 * self.ease("slider", grab as u8 as f32);
        self.fill(r(a.x + a.w * f - 10.0, cy - 10.0, 20.0, 20.0), 10.0, if t.dark { rgb(0x454548) } else { rgb(0xffffff) });
        self.stroke(r(a.x + a.w * f - 10.0, cy - 10.0, 20.0, 20.0), 10.0, t.edge);
        self.fill(r(a.x + a.w * f - d, cy - d, d * 2.0, d * 2.0), d, t.accent);
        new.filter(|n| *n != v)
    }
    /// Segmented control; returns the tapped segment.
    pub fn tabs(&mut self, key: &str, x: f32, y: f32, width: f32, items: &[&str], sel: usize) -> Option<usize> {
        let mut hit = None;
        let t = self.th;
        let natural: Vec<f32> = items.iter().map(|s| self.width(s, T_BODY, Semibold) + 26.0).collect();
        let sum: f32 = natural.iter().sum();
        // Fills a phone's width and keeps its natural size on a wide page.
        let k = ((width - 6.0) / sum).min(1.35);
        self.fill(r(x, y, sum * k + 6.0, 40.0), RADIUS, t.inset);
        self.stroke(r(x, y, sum * k + 6.0, 40.0), RADIUS, t.border);
        let left = |i: usize| natural[..i].iter().sum::<f32>() * k + x + 3.0;
        let (at, w) = (self.ease(&format!("{key}-x"), left(sel) - x), self.ease(&format!("{key}-w"), natural[sel] * k));
        let on = r(x + at, y + 3.0, w, 34.0);
        self.control(on, if t.dark { rgb(0x3a3c41) } else { rgb(0xffffff) }, t.border, t.border);
        self.fill(r(on.x + w / 2.0 - 8.0, on.bottom() - 3.0, 16.0, 3.0), 1.5, t.accent);
        for (i, s) in items.iter().enumerate() {
            let a = r(left(i), y, natural[i] * k, 40.0);
            if self.tap(a) {
                hit = Some(i);
            }
            let on = i == sel;
            let label = self.text.fit(s, T_BODY * self.s, Semibold, (a.w - 6.0) * self.s);
            self.label_center(&label, a, T_BODY, if on { Semibold } else { Regular }, if on { t.text } else { t.text2 });
        }
        hit
    }
    /// Settings row: icon, title and description on the left. Returns the area for a control on the right.
    pub fn row(&mut self, x: f32, y: f32, w: f32, icon: &str, title: &str, sub: &str, control: f32) -> (R, f32) {
        // Small phones have no room for a title and a wide control on one line.
        let tight = control > 90.0 && self.width(title, T_BODY, Regular) > w - control - 84.0;
        let stacked = tight || control > 140.0 && w < 420.0;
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
            self.icon(icon, false, x + 18.0, y + (body - I_M) / 2.0, I_M, t.text);
            self.label_fit(title, x + 56.0, ty + 15.0, T_BODY, Regular, t.text, tw);
            if !sub.is_empty() {
                self.para(sub, x + 56.0, ty + 20.0, tw, T_SMALL, t.text2);
            }
        }
        let c = if stacked { r(x + 56.0, y + h - 48.0, w - 72.0, 36.0) } else { r(a.right() - control - 16.0, y + (h - 36.0) / 2.0, control, 36.0) };
        (c, h + GAP_ROW)
    }
    pub fn toggle_row(&mut self, x: f32, y: f32, w: f32, icon: &str, title: &str, sub: &str, v: &mut bool) -> f32 {
        let (c, h) = self.row(x, y, w, icon, title, sub, 40.0);
        self.toggle(title, c.x, c.y + c.h / 2.0, *v);
        if self.tap(r(x, y, w, h - GAP_ROW)) {
            *v = !*v;
        }
        h
    }
    /// Dimmed page with a centred window. Returns the areas for the content and for the buttons below it.
    pub fn dialog(&mut self, title: &str, icon: Option<(&str, Color)>, w: f32, body_h: f32) -> (R, R) {
        let (sw, sh) = self.size();
        self.enabled = self.popup.is_none();
        let v = self.ease_from("dialog", 0.0, 1.0);
        self.fill(r(0.0, 0.0, sw, sh), 0.0, Color(0, 0, 0, (if self.th.dark { 130.0 } else { 80.0 } * v) as u8));
        let t = self.th;
        let room = sh - self.bars.0 - self.bars.1;
        if room < 210.0 {
            // A phone on its side with the keyboard: content on the left, buttons on the right, no title.
            let (w, h) = ((sw - 24.0).min(760.0), (body_h + 24.0).max(62.0).min(room - 8.0));
            let a = r((sw - w) / 2.0, self.bars.0 + (room - h) / 2.0, w, h);
            self.cv.shadow(a.scaled(self.s), R_OVER * self.s, 28.0 * self.s, 10.0 * self.s, Color(0, 0, 0, (90.0 * v) as u8));
            self.fill(a, R_OVER, t.popup);
            self.stroke(a, R_OVER, t.border);
            let bw = 216.0f32.min(w * 0.4);
            return (r(a.x + 16.0, a.y + 8.0, w - bw - 44.0, h - 16.0), r(a.right() - bw - 14.0, a.y + (h - H_CTRL) / 2.0, bw, H_CTRL));
        }
        let w = w.min(sw - 24.0);
        let (top, foot) = (58.0, 70.0);
        let h = (body_h + top + 16.0 + foot).min(sh - 24.0 - self.bars.0 - self.bars.1);
        let y = ((sh - h) / 2.0).min(sh - self.bars.1 - 12.0 - h).max(self.bars.0 + 12.0);
        let a = r((sw - w) / 2.0, y + (1.0 - v) * 14.0, w, h);
        self.cv.shadow(a.scaled(self.s), R_OVER * self.s, 28.0 * self.s, 10.0 * self.s, Color(0, 0, 0, (90.0 * v) as u8));
        self.fill(a, R_OVER, t.inset);
        // Rounded at the top, straight where the button area begins.
        self.cv.push_clip(r(a.x, a.y, w, h - foot).scaled(self.s));
        self.fill(r(a.x, a.y, w, h - foot + 20.0), R_OVER, t.popup);
        self.cv.pop_clip();
        self.fill(r(a.x, a.bottom() - foot, w, 1.0), 0.0, t.border);
        self.stroke(a, R_OVER, t.border);
        let mut x = a.x + 24.0;
        if let Some((i, c)) = icon {
            self.icon(i, true, x, a.y + 21.0, 24.0, c);
            x += 34.0;
        }
        self.label_fit(title, x, a.y + 40.0, T_SUB, Semibold, t.text, a.right() - 24.0 - x);
        (r(a.x + 24.0, a.y + top, w - 48.0, h - top - foot - 16.0), r(a.x + 24.0, a.bottom() - foot + 16.0, w - 48.0, H_CTRL))
    }
    /// Buttons of a dialog, equally wide. A single button takes the right half. Returns the tapped one.
    pub fn dialog_buttons(&mut self, a: R, items: &[(&str, Kind, bool)]) -> Option<usize> {
        let w = (a.w - 8.0) / 2.0;
        let first = 2 - items.len().min(2);
        let mut hit = None;
        for (i, (text, kind, on)) in items.iter().enumerate() {
            if self.button_on(r(a.x + (first + i) as f32 * (w + 8.0), a.y, w, a.h), "", text, *kind, *on) {
                hit = Some(i);
            }
        }
        hit
    }
    /// Paragraph that scrolls when the dialog is too small for it.
    pub fn dialog_text(&mut self, a: R, s: &str) {
        let y = self.begin_scroll("dialog-text", a);
        let h = self.para(s, a.x, y, a.w - 6.0, T_BODY, self.th.text2);
        self.end_scroll("dialog-text", a, y + h);
    }
    fn draw_toasts(&mut self) {
        let (sw, sh) = self.size();
        let mut y = sh - self.bottom - 12.0;
        for i in (0..self.toasts.len()).rev() {
            self.toasts[i].left -= self.dt;
            let (text, ok, left) = (self.toasts[i].text.clone(), self.toasts[i].ok, self.toasts[i].left);
            let w = (sw - 32.0).min(440.0);
            let h = self.para_height(&text, w - 60.0, T_BODY) + 22.0;
            y -= h + 8.0;
            let a = r((sw - w) / 2.0, y, w, h);
            let t = self.th;
            let c = if ok { t.ok } else { t.bad };
            self.glass_panel(a, RADIUS, true);
            self.fill(r(a.x + 5.0, a.y + 10.0, 3.0, h - 20.0), 1.5, c);
            self.icon(if ok { "check" } else { "error" }, true, a.x + 18.0, a.y + 12.0, 20.0, c);
            self.para(&text, a.x + 48.0, a.y + 11.0, w - 62.0, T_BODY, t.text);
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
    #[test]
    fn a_long_press_is_not_a_tap_and_a_drag_is_neither() {
        let mut u = ui();
        let b = r(10.0, 10.0, 100.0, 40.0);
        u.begin(&[Event::Down(20.0, 20.0)], 0.03);
        assert!(!u.long_press(b));
        let mut fired = 0;
        for _ in 0..12 {
            u.begin(&[], 0.1);
            fired += u.long_press(b) as i32;
        }
        assert_eq!(fired, 1, "reported once");
        u.begin(&[Event::Up(20.0, 20.0)], 0.03);
        assert!(!u.tap(b));
        u.begin(&[Event::Down(20.0, 20.0), Event::Move(20.0, 60.0)], 0.03);
        u.begin(&[], 0.1);
        u.begin(&[], 0.1);
        u.begin(&[], 0.1);
        u.begin(&[], 0.1);
        u.begin(&[], 0.1);
        assert!(!u.long_press(b));
    }
    #[test]
    fn a_grabbed_drag_keeps_its_owner_when_the_area_moves_away() {
        let mut u = ui();
        u.begin(&[Event::Down(20.0, 20.0), Event::Move(20.0, 40.0)], 0.016);
        assert!(u.grab("a", r(0.0, 0.0, 50.0, 50.0)).is_some());
        u.begin(&[Event::Move(20.0, 140.0)], 0.016);
        assert_eq!(u.grab("a", r(0.0, 100.0, 50.0, 50.0)), Some((0.0, 100.0)));
        assert!(u.grab("b", r(0.0, 0.0, 50.0, 50.0)).is_none());
        u.begin(&[Event::Up(20.0, 140.0)], 0.016);
        assert!(u.grab("a", r(0.0, 0.0, 50.0, 50.0)).is_none());
    }
    #[test]
    fn a_focused_field_scrolls_into_view() {
        let mut u = ui();
        let mut v = String::new();
        let mut frame = |u: &mut Ui, area: R, e: &[Event]| {
            u.begin(e, 0.016);
            let y = u.begin_scroll("s", area);
            let f = r(0.0, y + 300.0, 200.0, 40.0);
            u.text_field("f", f, &mut v, "");
            u.end_scroll("s", area, y + 500.0);
            u.end();
            f
        };
        let (tall, low) = (r(0.0, 0.0, 400.0, 390.0), r(0.0, 0.0, 400.0, 100.0));
        frame(&mut u, tall, &[]);
        frame(&mut u, tall, &[Event::Down(20.0, 320.0), Event::Up(20.0, 320.0)]);
        u.show_focus();
        let mut f = r(0.0, 0.0, 0.0, 0.0);
        for _ in 0..5 {
            f = frame(&mut u, low, &[]);
        }
        assert!(f.y >= 0.0 && f.bottom() <= 100.0, "{f:?}");
    }
}
