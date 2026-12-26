//! The windows that sections open in: their order, place, size and frame.
use crate::app::{group, App, Dialog, Page, NAV};
use crate::canvas::*;
use crate::text::Weight::Regular;
use crate::ui::*;
use winos_runtime::core::model::WindowFit;

/// Width of one title bar button.
const BTN: f32 = 44.0;
/// A window never gets smaller, except on a display that is smaller itself.
pub(crate) const MIN: (f32, f32) = (340.0, 200.0);

/// An open section. The last one in [`App::wins`] is in front.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Win {
    pub page: Page,
    pub max: bool,
    pub min: bool,
    /// Place and size as parts of the desktop, once moved: for a wide and for a tall one.
    pub at: [Option<[f32; 4]>; 2],
}
/// What the display offers: the desktop between the bars, and how windows are laid out on it.
#[derive(Clone, Copy)]
pub(crate) struct Desk {
    pub room: R,
    /// One window at a time, almost as large as the desktop.
    pub single: bool,
    /// Little height, as on a phone on its side.
    pub low: bool,
    /// The keyboard leaves room for little more than one field.
    pub tight: bool,
    /// Icons and Dashboard share one column.
    pub stack: bool,
}
/// Where the content of a page scrolls.
pub(crate) fn scroll_key(p: &Page) -> String {
    format!("page {:?}", group(p))
}

impl App {
    fn win_of(&self, p: &Page) -> Option<usize> {
        self.wins.iter().position(|w| group(&w.page) == group(p))
    }
    /// Brings the list of windows in line with the current page, which navigation changes directly.
    pub(crate) fn sync_windows(&mut self) {
        if self.page == Page::Home {
            self.wins.iter_mut().for_each(|w| w.min = true);
            return;
        }
        let w = match self.win_of(&self.page) {
            Some(i) => Win { page: self.page.clone(), min: false, ..self.wins.remove(i) },
            None => Win { page: self.page.clone(), max: self.full || self.snap.state.settings.desktop.windows == WindowFit::Full, min: false, at: [None; 2] },
        };
        self.wins.push(w);
    }
    /// The window in front, unless the desktop is.
    pub(crate) fn active(&self) -> Option<&Win> {
        self.wins.last().filter(|w| !w.min && self.page != Page::Home)
    }
    /// Shows an open window as it is.
    pub(crate) fn activate(&mut self, p: Page) {
        if self.page != p {
            let old = std::mem::replace(&mut self.page, p);
            if old != Page::Home {
                self.back.push(old);
            }
            self.back.truncate(20);
        }
    }
    /// What a taskbar button or a shortcut does: brings the window back or opens it.
    pub(crate) fn show(&mut self, p: &Page) {
        match self.win_of(p) {
            Some(i) => self.activate(self.wins[i].page.clone()),
            None => self.go(p.clone()),
        }
    }
    /// The page that is in front once the window of `p` is gone.
    fn leave(&mut self, p: &Page) {
        self.back.retain(|b| group(b) != group(p));
        if group(&self.page) == group(p) {
            let next = self.wins.iter().rev().find(|w| !w.min && group(&w.page) != group(p) && !self.single);
            self.page = next.map_or(Page::Home, |w| w.page.clone());
        }
    }
    /// Puts a window away. Its button in the taskbar brings it back.
    pub(crate) fn minimize(&mut self, ui: &mut Ui, p: &Page) {
        self.wins.iter_mut().filter(|w| group(&w.page) == group(p)).for_each(|w| w.min = true);
        self.leave(p);
        ui.blur();
    }
    pub(crate) fn close(&mut self, ui: &mut Ui, p: &Page) {
        self.wins.retain(|w| group(&w.page) != group(p));
        self.leave(p);
        ui.blur();
    }
    /// Place of a window inside the desktop.
    pub(crate) fn place(&self, w: &Win, n: usize, d: &Desk) -> R {
        let room = d.room;
        if w.max || d.tight {
            return room;
        }
        if d.single {
            let m = 8.0;
            return r(room.x + m, room.y + m.min(room.h - 100.0), room.w - 2.0 * m, room.h - 2.0 * m);
        }
        let (mw, mh) = (MIN.0.min(room.w), MIN.1.min(room.h));
        if let Some([x, y, fw, fh]) = w.at[(room.h > room.w) as usize] {
            let (ww, wh) = ((fw * room.w).clamp(mw, room.w), (fh * room.h).clamp(mh, room.h));
            return r(room.x + (x * room.w).clamp(0.0, room.w - ww), room.y + (y * room.h).clamp(0.0, room.h - wh), ww, wh);
        }
        // Later windows are a little lower, so the title bars of the others stay in reach.
        let step = (n % 4) as f32;
        let (ww, wh, y, by) =
            if d.low { ((room.w * 0.84).min(980.0), room.h - 8.0, 4.0, 0.0) } else { ((room.w * 0.80).clamp(560.0, 1040.0).min(room.w - 24.0), room.h - 44.0, 20.0, 22.0) };
        let (ww, wh) = (ww.max(mw), wh.max(mh));
        let x = (room.w - ww) / 2.0 + if d.low { (step - 1.5 * (n > 0) as u8 as f32) * 26.0 } else { step * 22.0 };
        r(room.x + x.clamp(0.0, room.w - ww), room.y + (y + step * by).clamp(0.0, room.h - wh), ww, wh)
    }
    /// Remembers a place that the user chose.
    fn put(&mut self, p: &Page, d: &Desk, a: R) {
        let room = d.room;
        let (w, h) = (a.w.clamp(MIN.0.min(room.w), room.w), a.h.clamp(MIN.1.min(room.h), room.h));
        let (x, y) = ((a.x - room.x).clamp(0.0, room.w - w), (a.y - room.y).clamp(0.0, room.h - h));
        if let Some(i) = self.win_of(p) {
            self.wins[i].at[(room.h > room.w) as usize] = Some([x / room.w, y / room.h, w / room.w, h / room.h]);
        }
    }
    /// Draws every visible window, and the desktop below them where it can be seen.
    pub(crate) fn windows(&mut self, ui: &mut Ui, d: Desk, bar: R, free: bool) {
        self.single = d.single;
        self.sync_windows();
        let on = free && self.dialog.is_none();
        let seen = |me: &Self| -> Vec<(Win, R)> {
            let one = me.active().is_some_and(|w| d.single || d.tight || w.max);
            let all = me.wins.iter().filter(|w| !w.min && me.page != Page::Home);
            let l: Vec<(Win, R)> = all.enumerate().map(|(n, w)| (w.clone(), me.place(w, n, &d))).collect();
            if one {
                l[l.len() - 1..].to_vec()
            } else {
                l
            }
        };
        let mut wins = seen(self);
        // A finger on a window behind brings it to the front, and the same touch works in it.
        if let Some((x, y)) = ui.press().filter(|(x, y)| on && ui.enabled && !bar.contains(*x, *y)) {
            if let Some(i) = wins.iter().rposition(|w| w.1.contains(x, y)).filter(|i| i + 1 < wins.len()) {
                // Places stay as they are; only the order changes.
                for (w, a) in &wins {
                    self.put(&w.page, &d, *a);
                }
                self.activate(wins[i].0.page.clone());
                self.sync_windows();
                wins = seen(self);
                ui.busy = true;
            }
        }
        let front = wins.last().cloned();
        #[cfg(test)]
        {
            self.win = front.as_ref().map(|f| f.1);
            self.rects = wins.iter().map(|w| (w.0.page.clone(), w.1)).collect();
        }
        let full = front.as_ref().is_some_and(|w| w.0.max || d.tight);
        // A window that fills the desktop also colours the strips beside a camera and behind the status bar.
        let whole = r(0.0, 0.0, ui.size().0, d.room.bottom());
        self.paint_wall(ui, front.as_ref().map(|w| if full { whole } else { w.1 }));
        let above = |i: usize| -> Vec<R> { std::iter::once(bar).chain(wins[i..].iter().map(|w| w.1)).collect() };
        // On a phone a window leaves only thin strips of the desktop, so its icons are not drawn.
        if front.is_none() || !d.single && !full {
            ui.enabled = on;
            ui.set_mask(&above(0));
            self.desktop(ui, &d);
        }
        for (i, (w, a)) in wins.iter().enumerate() {
            let last = i + 1 == wins.len();
            // Nothing of a window that lies completely behind another one can be seen.
            if !last && wins[i + 1..].iter().any(|o| o.1.contains(a.x, a.y) && o.1.contains(a.right() - 0.1, a.bottom() - 0.1)) {
                continue;
            }
            ui.enabled = on && last;
            ui.set_mask(&above(i + 1));
            self.window(ui, w, *a, &d, last, full.then_some(whole));
        }
        ui.set_mask(&[]);
    }
    fn window(&mut self, ui: &mut Ui, w: &Win, a: R, d: &Desk, front: bool, whole: Option<R>) {
        let t = ui.th;
        let page = w.page.clone();
        let name = scroll_key(&page);
        let max = whole.is_some();
        let v = ui.ease_from(&format!("window {name}"), 0.0, 1.0);
        let a = if max { a } else { r(a.x, a.y + (1.0 - v) * 26.0, a.w, a.h) };
        let (rad, s) = (if max { 0.0 } else { R_OVER }, ui.s);
        if !max {
            ui.cv.shadow(a.scaled(s), rad * s, 26.0 * s, 10.0 * s, Color(0, 0, 0, if front { 110 } else { 60 }));
        }
        let back = whole.unwrap_or(a);
        ui.cv.panel(back.scaled(s), rad * s, t.bg_top, t.bg, 260.0 * s);
        if !max {
            ui.stroke(a, rad, if t.dark { Color(255, 255, 255, 34) } else { Color(0, 0, 0, 50) });
        }
        // Title bar. With the keyboard on a low display there is only room for the page.
        let th = if d.tight {
            0.0
        } else if d.low {
            36.0
        } else {
            40.0
        };
        if th > 0.0 && self.title_bar(ui, w, a, th, front, d) {
            return;
        }
        // Content
        let area = r(a.x + 1.0, a.y + th, a.w - 2.0, a.h - th - 1.0);
        self.view = (area.w, area.h);
        ui.compact = d.low;
        let y = ui.begin_scroll(&name, area);
        let pad = if area.w < 600.0 {
            13.0
        } else if d.low {
            18.0
        } else {
            26.0
        };
        let cw = (area.w - pad * 2.0).min(1080.0);
        // A new page rises into place.
        let key = format!("enter {page:?} {}", page == Page::Settings && self.settings_open);
        let rise = (1.0 - ui.ease_from(&key, 0.0, 1.0)) * 14.0;
        let (x, top) = (area.x + pad, y + if d.low { 4.0 } else { 8.0 } + rise);
        let end = match page {
            Page::Home | Page::Apps => self.apps(ui, x, top, cw),
            Page::Add => self.add(ui, x, top, cw),
            Page::Runtime => self.runtime(ui, x, top, cw),
            Page::Files => self.files(ui, x, top, cw),
            Page::Settings => self.settings(ui, x, top, cw),
            Page::Diagnostics => self.diagnostics(ui, x, top, cw),
            Page::App(id) => self.app_page(ui, x, top, cw, &id),
        };
        ui.end_scroll(&name, area, end - rise + pad);
        ui.compact = false;
        if front && !d.single && !w.max && !d.tight {
            self.size_mark(ui, a);
        }
    }
    /// Returns true when the window went away.
    fn title_bar(&mut self, ui: &mut Ui, w: &Win, a: R, th: f32, front: bool, d: &Desk) -> bool {
        let t = ui.th;
        let page = &w.page;
        let (_, icon, name) = NAV.iter().find(|n| n.0 == *group(page)).unwrap().clone();
        let mut title = name.to_string();
        let mut x = a.x + 14.0;
        let y = a.y + (th - 20.0) / 2.0;
        if let Page::App(id) = page {
            title = self.snap.state.app(id).map_or(title, |p| p.name.clone());
            self.app_icon(ui, id, &title, r(x, y, 20.0, 20.0));
        } else {
            ui.section_icon(icon, r(x, y, 20.0, 20.0));
        }
        x += 30.0;
        let right = a.right() - BTN * 3.0 - if w.max { 0.0 } else { 2.0 };
        ui.label_fit(&title, x, a.y + th / 2.0 + 4.5, T_SMALL + 0.5, Regular, if front { t.text } else { t.text2 }, right - x - 8.0);
        for i in 0..3 {
            let b = r(right + i as f32 * BTN, a.y + 1.0, BTN, th - 3.0);
            let (hit, held) = (ui.tap(b), ui.held(b));
            if held {
                ui.fill(b.inset(2.0), R_CTRL, if i == 2 { rgb(0xc42b1c) } else { t.hover });
            }
            let c = if held && i == 2 {
                rgb(0xffffff)
            } else if front {
                t.text
            } else {
                t.text2
            };
            let (cx, cy) = b.center();
            match i {
                0 => ui.fill(r(cx - 5.5, cy - 0.5, 11.0, 1.2), 0.0, c),
                1 if w.max => {
                    ui.stroke(r(cx - 2.5, cy - 5.5, 8.0, 8.0), 2.0, c);
                    ui.fill(r(cx - 5.5, cy - 2.5, 8.0, 8.0), 2.0, t.bg_top);
                    ui.stroke(r(cx - 5.5, cy - 2.5, 8.0, 8.0), 2.0, c);
                }
                1 => ui.stroke(r(cx - 5.5, cy - 5.5, 11.0, 11.0), 2.0, c),
                _ => ui.icon("close", false, cx - 7.0, cy - 7.0, 14.0, c),
            }
            if hit {
                match i {
                    0 => self.minimize(ui, page),
                    1 => {
                        self.full = !w.max;
                        self.wins.iter_mut().filter(|o| o.page == *page).for_each(|o| o.max = !w.max);
                    }
                    _ => self.close(ui, page),
                }
                return i != 1;
            }
        }
        if front && !d.single && !w.max {
            self.move_and_size(ui, page, a, th, right, d);
        }
        false
    }
    fn move_and_size(&mut self, ui: &mut Ui, page: &Page, a: R, th: f32, right: f32, d: &Desk) {
        if let Some((dx, dy)) = ui.grab("move", r(a.x, a.y, right - a.x, th)) {
            self.put(page, d, r(a.x + dx, a.y + dy, a.w, a.h));
            ui.busy = true;
        }
        // Corners first, because they are part of the edges too. The factors say which sides follow the finger.
        let (e, c) = (9.0, 26.0);
        let handles = [
            ("size-br", r(a.right() - c, a.bottom() - c, c, c), (0.0, 1.0, 1.0)),
            ("size-bl", r(a.x, a.bottom() - c, c, c), (1.0, -1.0, 1.0)),
            ("size-r", r(a.right() - e, a.y + th, e, a.h - th), (0.0, 1.0, 0.0)),
            ("size-l", r(a.x, a.y + th, e, a.h - th), (1.0, -1.0, 0.0)),
            ("size-b", r(a.x, a.bottom() - e, a.w, e), (0.0, 0.0, 1.0)),
        ];
        for (key, h, (px, kw, kh)) in handles {
            if let Some((dx, dy)) = ui.grab(key, h) {
                let room = d.room;
                let w = (a.w + dx * kw).min(if px > 0.0 { a.right() - room.x } else { room.right() - a.x }).max(MIN.0.min(room.w));
                let h = (a.h + dy * kh).min(room.bottom() - a.y).max(MIN.1.min(room.h));
                self.put(page, d, r(if px > 0.0 { a.right() - w } else { a.x }, a.y, w, h));
                ui.busy = true;
            }
        }
    }
    /// The small mark in the corner that shows where a window can be sized.
    pub(crate) fn size_mark(&self, ui: &mut Ui, a: R) {
        let c = ui.th.text2.a(120);
        for (x, y) in [(6.0, 6.0), (10.5, 6.0), (6.0, 10.5)] {
            ui.fill(r(a.right() - x - 2.0, a.bottom() - y - 2.0, 2.2, 2.2), 1.1, c);
        }
    }
    /// Whether something modal other than the taskbar's own panels is open.
    pub(crate) fn modal(&self) -> bool {
        !matches!(self.dialog, None | Some(Dialog::Start | Dialog::Activity))
    }
}
