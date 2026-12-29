//! The desktop: wallpaper, icons, taskbar, Start menu and the window every section opens in.
use crate::app::{group, logo, page_key, section, App, Dialog, HostCmd, Page, Pick, NAV};
use crate::canvas::*;
use crate::screens::{ago, size_text};
use crate::text::Weight::{Regular, Semibold};
use crate::ui::*;
use crate::wallpaper;
use crate::windows::Desk;
use winos_runtime::core::model::*;
use winos_runtime::install;
use winos_runtime::probe::Graphics;

/// Room for the clock at the right end of the taskbar, with and without the date.
const CLOCK: f32 = 72.0;
const CLOCK_SHORT: f32 = 48.0;

fn local() -> libc::tm {
    // SAFETY: `tm` is a plain C structure, and both pointers are valid for the call.
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        tm
    }
}
fn date(tm: &libc::tm) -> String {
    format!("{}-{:02}-{:02}", tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday)
}
/// Minutes since 1970; the clock is drawn again when it changes.
pub(crate) fn minute() -> i64 {
    now() as i64 / 60
}
/// Height of the taskbar.
pub(crate) fn bar_height(d: &Desktop, stack: bool, low: bool) -> f32 {
    let i = d.bar_size as usize;
    match (low, stack && d.labels) {
        (true, _) => [40.0, 46.0, 52.0][i],
        (_, true) => [54.0, 60.0, 68.0][i],
        _ => [46.0, 54.0, 62.0][i],
    }
}
/// One button of the taskbar.
struct Button {
    key: String,
    name: String,
    /// Open window of a section, and whether it is in front.
    open: bool,
    front: bool,
}

impl App {
    /// Draws the wallpaper, except where an opaque window hides it.
    pub(crate) fn paint_wall(&mut self, ui: &mut Ui, cover: Option<R>) {
        let key = (ui.cv.w, ui.cv.h, ui.th.dark);
        if self.wall.as_ref().is_none_or(|w| (w.0, w.1, w.2) != key) {
            // Tests open thousands of apps; the picture has a test of its own.
            let px = if cfg!(test) { vec![[0, 0, 0, 255]; (key.0 * key.1) as usize] } else { wallpaper::render(key.0, key.1, key.2) };
            self.wall = Some((key.0, key.1, key.2, px));
        }
        let s = ui.s;
        ui.cv.blit(&self.wall.as_ref().unwrap().3, cover.map(|c| c.inset(R_OVER).scaled(s)));
    }
    pub(crate) fn main_view(&mut self, ui: &mut Ui) {
        let (w, h) = ui.size();
        let [it, ir, ib, il] = self.insets;
        let job = self.svc.take_job();
        if let Some(j) = job {
            self.job_done(ui, j);
        }
        self.minute = minute();
        let running = self.snap.job.as_ref().is_some_and(|j| !j.done);
        let free = ui.enabled && !running;
        let set = self.snap.state.settings.desktop.clone();
        let (iw, low) = (w - il - ir, h < 480.0);
        // A small phone on its side still has room for icons beside the Dashboard.
        let single = iw < if w > h { 480.0 } else { 600.0 };
        let stack = match set.layout {
            DeskLayout::Auto => single,
            DeskLayout::Portrait => true,
            DeskLayout::Landscape => false,
        };
        let bh = bar_height(&set, single, low);
        let bar = r(0.0, h - bh - ib, w, bh + ib);
        ui.bottom = bar.h;
        // The soft keyboard covers the taskbar; windows end above it.
        let left = h - bar.h.max(self.kb) - it;
        let desk = Desk { room: r(il, it, iw, left.max(60.0)), single, low, tight: self.kb > 0.0 && left < 200.0, stack };
        self.windows(ui, desk, bar, free);
        ui.enabled = free && !self.modal();
        self.taskbar(ui, r(bar.x, bar.y, bar.w, bh), bar, single);
        ui.enabled = free && self.dialog.is_none();
        self.context(ui);
        if running {
            self.job_dialog(ui);
        } else if let Some(d) = self.dialog.take() {
            self.show_dialog(ui, d);
        }
    }

    // ---- taskbar ---------------------------------------------------------
    fn buttons(&self, set: &Desktop) -> Vec<Button> {
        let mut keys: Vec<String> = set.pins.iter().filter(|k| self.key_exists(k)).cloned().collect();
        // A window without a pinned button gets one while it is open.
        for w in &self.wins {
            let k = page_key(group(&w.page)).to_string();
            if !keys.contains(&k) {
                keys.push(k);
            }
        }
        let l = keys.into_iter().map(|key| {
            let page = section(&key).map(|s| s.0);
            let open = page.as_ref().is_some_and(|p| self.wins.iter().any(|w| group(&w.page) == p));
            Button { name: self.bar_name(&key), open, front: page.is_some_and(|p| *group(&self.page) == p), key }
        });
        l.collect()
    }
    fn taskbar(&mut self, ui: &mut Ui, a: R, whole: R, phone: bool) {
        let t = ui.th;
        let set = self.snap.state.settings.desktop.clone();
        ui.glass_fill(whole, 0.0);
        ui.fill(r(a.x, a.y, a.w, 1.0), 0.0, if t.dark { Color(255, 255, 255, 26) } else { Color(255, 255, 255, 150) });
        let size = set.bar_size as usize;
        let (is, cap) = ([22.0f32, 26.0, 31.0][size].min(a.h - 14.0), [44.0, 48.0, 56.0][size]);
        // Names stand below the icons on a narrow display and beside them on a wide one.
        let (under, beside) = (set.labels && phone, set.labels && !phone);
        let clock = if under { CLOCK_SHORT } else { CLOCK };
        let (left, right) = (self.insets[3] + 6.0, a.w - self.insets[1] - 6.0);
        let room = right - left - clock;
        let mut list = self.buttons(&set);
        // With names beside the icons, Start and More get room for their names too.
        let beside_w = |ui: &mut Ui, name: &str| (ui.width(name, T_SMALL, Regular) + is + 28.0).min(136.0);
        let (start_w, more_w) = if beside { (beside_w(ui, "Start"), beside_w(ui, "More")) } else { (cap, cap) };
        let wide = |ui: &mut Ui, b: &Button| if beside { (ui.width(&b.name, T_SMALL, Regular) + is + 28.0).min(136.0) } else { cap };
        // How many buttons fit beside Start, Search and the button for the rest.
        let sum = |ui: &mut Ui, l: &[Button]| l.iter().map(|b| wide(ui, b)).sum::<f32>();
        let all = sum(ui, &list);
        let mut search = if phone { cap } else { 148.0 };
        if !phone && start_w + search + all > room {
            search = cap;
        }
        let mut n = list.len();
        if phone {
            // Buttons get closer before one of them goes to the menu.
            let most = (room / 42.0).floor() as usize - 2;
            if n > most {
                n = most.saturating_sub(1);
            }
        } else {
            while n > 0 && start_w + search + sum(ui, &list[..n]) + if n < list.len() { more_w } else { 0.0 } > room {
                n -= 1;
            }
        }
        // The window in front keeps its button.
        if let Some(i) = list.iter().position(|b| b.front).filter(|i| *i >= n && n > 0) {
            list.swap(n - 1, i);
        }
        let more = n < list.len();
        let bw = if phone { (room / (n + 2 + more as usize) as f32).min(if under { 60.0 } else { cap }) } else { cap };
        if phone {
            search = bw;
        }
        let (sw, mw) = if phone { (bw, bw) } else { (start_w, more_w) };
        let total = sw + search + if phone { bw * n as f32 } else { sum(ui, &list[..n]) } + if more { mw } else { 0.0 };
        // Centred on the display when the clock leaves room for it.
        let mut x = ((a.w - total) / 2.0).clamp(left, (right - clock - total).max(left));
        if phone {
            x = left + (room - total) / 2.0;
        }
        let start = matches!(self.dialog, Some(Dialog::Start));
        let back = |ui: &mut Ui, b: R, on: bool| {
            if on || ui.held(b) {
                let i = r(b.x + 2.0, b.y + 5.0, b.w - 4.0, b.h - 10.0);
                ui.fill(i, R_CTRL, if t.dark { Color(255, 255, 255, 26) } else { Color(255, 255, 255, 170) });
                ui.stroke(i, R_CTRL, t.border);
            }
        };
        // Place of the icon in a button, and the name below it.
        let face = |ui: &mut Ui, b: R, name: &str| {
            if under {
                ui.label_center(name, r(b.x + 1.0, b.bottom() - 21.0, b.w - 2.0, 12.0), 10.0, Regular, t.text);
            }
            r(b.x + (b.w - is) / 2.0, b.y + (b.h - is) / 2.0 - if under { 9.0 } else { 0.5 }, is, is)
        };
        // Icon and name side by side on a wide display, as the list buttons show them.
        let named = |ui: &mut Ui, b: R, name: &str| {
            if beside {
                ui.label_fit(name, b.x + is + 18.0, b.y + b.h / 2.0 + 4.5, T_SMALL, Regular, t.text, b.w - is - 24.0);
                r(b.x + 10.0, b.y + (b.h - is) / 2.0 - 0.5, is, is)
            } else {
                face(ui, b, name)
            }
        };
        let b = r(x, a.y, sw, a.h);
        let hit = ui.tap(b);
        back(ui, b, start && self.find.is_empty());
        let i = named(ui, b, "Start");
        logo(ui, i.inset(-0.5));
        if hit {
            self.find.clear();
            self.dialog = (!start).then_some(Dialog::Start);
            ui.blur();
        }
        x += sw;
        let b = r(x, a.y, search, a.h);
        let hit = ui.tap(b);
        if search < 100.0 {
            back(ui, b, false);
            let i = face(ui, b, "Search");
            ui.icon("search", false, i.x + (is - I_M) / 2.0, i.y + (is - I_M) / 2.0, I_M, t.text);
        } else {
            let p = r(b.x + 6.0, b.y + (a.h - 34.0) / 2.0, search - 12.0, 34.0);
            ui.fill(p, RADIUS, if t.dark { Color(255, 255, 255, 22) } else { Color(255, 255, 255, 190) });
            ui.stroke(p, RADIUS, t.border);
            ui.icon("search", false, p.x + 12.0, p.y + 9.0, 16.0, t.text);
            ui.label("Search", p.x + 36.0, p.y + 22.0, T_SMALL + 0.5, Regular, t.text);
        }
        if hit {
            self.find.clear();
            self.dialog = Some(Dialog::Start);
            ui.focus("start-search");
        }
        x += search;
        for k in &list[..n] {
            let cw = if phone { bw } else { wide(ui, k) };
            let b = r(x, a.y, cw, a.h);
            if ui.long_press(b) {
                self.bar_menu(ui, b, &k.key);
            }
            let hit = ui.tap(b);
            back(ui, b, k.front && set.marks);
            let i = if beside {
                ui.label_fit(&k.name, b.x + is + 18.0, b.y + b.h / 2.0 + 4.5, T_SMALL, Regular, t.text, cw - is - 24.0);
                r(b.x + 10.0, b.y + (b.h - is) / 2.0 - 0.5, is, is)
            } else {
                face(ui, b, &k.name)
            };
            self.key_icon(ui, &k.key, i);
            let v = ui.ease(&format!("bar-{}", k.key), k.front as u8 as f32);
            if set.marks && (k.open || v > 0.0) {
                let pw = 6.0 + 11.0 * v;
                let mx = if beside { i.x + is / 2.0 } else { b.x + cw / 2.0 };
                ui.fill(r(mx - pw / 2.0, b.bottom() - if under { 6.0 } else { 8.0 }, pw, 3.0), 1.5, t.text2.mix(t.accent, v));
            }
            if hit {
                self.dialog = None;
                self.press_button(ui, &k.key);
            }
            x += cw;
        }
        if more {
            let b = r(x, a.y, mw, a.h);
            let hit = ui.tap(b);
            back(ui, b, false);
            let i = named(ui, b, "More");
            ui.icon("more", false, i.x + (is - I_M) / 2.0, i.y + (is - I_M) / 2.0, I_M, t.text);
            if hit {
                self.dialog = None;
                ui.open_menu("bar-more", b, "", list[n..].iter().map(|b| (b.name.clone(), b.open)).collect());
            }
        }
        if let Some(b) = ui.take_pick("bar-more").and_then(|i| list.get(n + i)) {
            self.press_button(ui, &b.key.clone());
        }
        // Clock
        let tm = local();
        let c = r(right - clock + 2.0, a.y, clock, a.h);
        let hit = ui.tap(c);
        back(ui, c, matches!(self.dialog, Some(Dialog::Activity)));
        let time = format!("{:02}:{:02}", tm.tm_hour, tm.tm_min);
        let lines = if under { vec![time] } else { vec![time, date(&tm)] };
        for (k, s) in lines.iter().enumerate() {
            let w = ui.width(s, T_CAP, Regular);
            let y = if under { 4.0 } else { -3.0 + k as f32 * 15.0 };
            ui.label(s, c.right() - 6.0 - w, a.y + a.h / 2.0 + y, T_CAP, Regular, t.text);
        }
        if hit {
            self.dialog = (!matches!(self.dialog, Some(Dialog::Activity))).then_some(Dialog::Activity);
        }
    }
    /// A section is opened, brought back or put away; a program starts.
    fn press_button(&mut self, ui: &mut Ui, key: &str) {
        match section(key) {
            Some((p, ..)) if *group(&self.page) == p => self.minimize(ui, &p),
            Some((p, ..)) => self.show(&p),
            None => self.open_key(ui, key),
        }
    }

    // ---- desktop ---------------------------------------------------------
    /// The workspace: icons and the Dashboard, each with room of its own.
    pub(crate) fn desktop(&mut self, ui: &mut Ui, d: &Desk) {
        let room = d.room;
        let set = self.snap.state.settings.desktop.clone();
        if !self.snap.ready {
            let y = ui.begin_scroll("desk", room);
            let w = (room.w - 32.0).min(480.0);
            let end = self.setup_card(ui, room.x + (room.w - w) / 2.0, y + 20.0, w);
            ui.end_scroll("desk", room, end + 12.0);
            return;
        }
        let first = set.side == DashSide::Before;
        if d.stack {
            // Portrait: one column that scrolls as a whole.
            let mut y = ui.begin_scroll("desk", room);
            let (x, w) = (room.x + 12.0, room.w - 24.0);
            if set.dashboard && first {
                y = self.dashboard(ui, x, y + 14.0, w, false, false);
            }
            let icons = r(room.x + 8.0, y + 10.0, room.w - 16.0, 0.0);
            y = self.desk_icons(ui, icons, room);
            if set.dashboard && !first {
                y = self.dashboard(ui, x, y + 6.0, w, false, false);
            }
            ui.end_scroll("desk", room, y + 12.0);
        } else {
            // Landscape: two areas side by side that scroll on their own.
            let side = match (set.dashboard, set.collapsed) {
                (false, _) => 0.0,
                (_, true) => 60.0,
                _ => (room.w * 0.34).clamp(250.0, 300.0) + 28.0,
            };
            let icons = r(room.x + if first { side } else { 0.0 }, room.y, room.w - side, room.h);
            let y = ui.begin_scroll("desk", icons);
            let top = if d.low { 4.0 } else { 12.0 };
            let end = self.desk_icons(ui, r(icons.x + 10.0, y + top, icons.w - 20.0, icons.h - 2.0 * top), icons);
            ui.end_scroll("desk", icons, end + if d.low { 0.0 } else { 8.0 });
            if side > 0.0 {
                let a = r(if first { room.x } else { room.right() - side }, room.y, side, room.h);
                let y = ui.begin_scroll("dash", a);
                let end = self.dashboard(ui, a.x + 14.0, y + if d.low { 7.0 } else { 14.0 }, side - 28.0, true, d.low);
                ui.end_scroll("dash", a, end + 4.0);
            }
        }
        // What is left of the desktop has a menu too.
        if ui.long_press(room) {
            let at = ui.finger().0;
            self.desk_menu(ui, r(at.0, at.1, 1.0, 1.0));
        }
    }
    /// Shortcuts in `a`. With a height they fill columns while they fit, else rows that scroll.
    fn desk_icons(&mut self, ui: &mut Ui, a: R, clip: R) -> f32 {
        let set = self.snap.state.settings.desktop.clone();
        if !set.icons {
            self.lift = None;
            return a.y;
        }
        let keys = set.visible(&self.snap.state.apps);
        let n = keys.len();
        let (is, gap) = ([40.0, 48.0, 60.0][set.icon_size as usize], [-12.0, 0.0, 16.0][set.spacing as usize]);
        // Rows are a little closer on a low display, where three of them fit.
        let (cw, ch) = (is + 40.0 + gap, is + if clip.h < 340.0 { 44.0 } else { 50.0 } + gap * 0.5);
        let columns = a.h > 0.0;
        let fit = ((a.w / cw).floor() as usize).max(if columns { 1 } else { 3 });
        let rows = ((a.h / ch).floor() as usize).max(1);
        let down = columns && n <= rows * fit;
        let cw = if columns { cw.min(a.w) } else { a.w / fit as f32 };
        let cell = |i: usize| {
            let (c, l) = if down { (i / rows, i % rows) } else { (i % fit, i / fit) };
            r(a.x + c as f32 * cw, a.y + l as f32 * ch, cw, ch)
        };
        // A shortcut that was held and then moved follows the finger.
        let ((fx, fy), touching) = ui.finger();
        let moving = self.lift.is_some() && ui.dragging();
        let mut target = None;
        if moving {
            ui.close_popup();
            ui.capture("lift");
            let edge = 34.0;
            if fy > clip.bottom() - edge {
                ui.nudge("desk", 6.0);
            } else if fy < clip.y + edge {
                ui.nudge("desk", -6.0);
            }
            let near = |i: &usize| {
                let (x, y) = cell(*i).center();
                (x - fx).hypot(y - fy)
            };
            target = (0..n).min_by(|a, b| near(a).total_cmp(&near(b)));
        }
        for (i, key) in keys.iter().enumerate() {
            let c = cell(i);
            if !ui.visible(c) {
                continue;
            }
            let lifted = moving && self.lift.as_ref() == Some(key);
            if ui.long_press(c) {
                self.lift = Some(key.clone());
                self.icon_menu(ui, c, key);
            }
            let hit = ui.tap(c);
            if ui.held(c) || target == Some(i) {
                ui.fill(c.inset(2.0), R_CTRL, Color(255, 255, 255, 46));
                ui.stroke(c.inset(2.0), R_CTRL, Color(255, 255, 255, 70));
            }
            if !lifted {
                self.shortcut(ui, key, c, is);
            }
            if hit {
                self.open_key(ui, key);
            }
        }
        if let Some(key) = self.lift.clone() {
            if moving {
                self.shortcut(ui, &key, r(fx - cw / 2.0, fy - is / 2.0 - 9.0, cw, ch), is);
                ui.busy = true;
            }
            if !touching {
                self.lift = None;
                if let Some(to) = target {
                    // Dropped on a later place, the others move up to make room.
                    let from = keys.iter().position(|k| *k == key).unwrap_or(0);
                    let before = if to > from { keys.get(to + 1) } else { keys.get(to) };
                    let apps = self.snap.state.apps.clone();
                    self.desk_set(|d| d.move_before(&apps, &key, before.map(String::as_str)));
                }
            }
        }
        a.y + if n == 0 { 0.0 } else { (0..n).map(|i| cell(i).bottom() - a.y).fold(0.0, f32::max) }
    }
    fn shortcut(&mut self, ui: &mut Ui, key: &str, c: R, is: f32) {
        let ic = r(c.x + (c.w - is) / 2.0, c.y + 9.0, is, is);
        self.key_icon(ui, key, ic);
        if key_app(key).and_then(|id| self.snap.state.app(id)).is_some_and(|p| p.last_error.is_some() || !self.svc.app_exists(p)) {
            ui.fill(r(ic.right() - 12.5, ic.y - 4.5, 17.0, 17.0), 8.5, rgb(0xffffff));
            ui.icon("error", true, ic.right() - 12.0, ic.y - 4.0, 16.0, rgb(0xc42b1c));
        }
        ui.desk_label(&self.shortcut_name(key), r(c.x + 2.0, ic.bottom() + 4.0, c.w - 4.0, 34.0));
    }

    // ---- Dashboard -------------------------------------------------------
    /// Panels on the desktop: the program used last, the state of the system and recent activity.
    fn dashboard(&mut self, ui: &mut Ui, x: f32, mut y: f32, w: f32, side: bool, low: bool) -> f32 {
        let t = ui.th;
        // Lower rows, so everything fits beside the icons of a phone on its side.
        let (hh, gap) = if low { (36.0, 6.0) } else { (40.0, 8.0) };
        let set = self.snap.state.settings.desktop.clone();
        let snap = self.snap.clone();
        if side && set.collapsed {
            // Only a button at the edge remains.
            let b = r(x - 6.0, y, 44.0, 44.0);
            ui.wall_panel(b);
            if ui.icon_button(b, "speed", false, t.text) {
                self.desk_set(|d| d.collapsed = false);
            }
            return y + 50.0;
        }
        let h = r(x, y, w, hh);
        ui.wall_panel(h);
        ui.label_fit("Dashboard", x + 16.0, y + hh / 2.0 + 5.0, T_BODY - 0.5, Semibold, t.text, w - 100.0);
        let v = ui.ease("dash-open", !set.collapsed as u8 as f32);
        if ui.long_press(h) {
            self.dash_menu(ui, h);
        }
        let menu = ui.icon_button(r(h.right() - 80.0, y + 1.0, 38.0, hh - 2.0), "more", false, t.text2);
        let fold = r(h.right() - 42.0, y + 1.0, 38.0, hh - 2.0);
        let hit = ui.tap(r(x, y, w - 84.0, hh)) | ui.icon_button(fold, if v > 0.5 { "down" } else { "right" }, false, t.text2);
        if menu {
            self.dash_menu(ui, r(h.right() - 80.0, y + 1.0, 38.0, 38.0));
        }
        if hit {
            self.desk_set(|d| d.collapsed = !d.collapsed);
        }
        y += hh + gap;
        if set.collapsed {
            return y;
        }
        let last = snap.state.apps.iter().max_by_key(|a| (a.last_run, a.added));
        if let Some(a) = last.filter(|_| set.recent) {
            let c = r(x, y, w, 72.0);
            let main = if a.kind == AppKind::Installer { "Install" } else { "Open" };
            // A narrow Dashboard has only the symbol, so the name stays readable.
            let main = if w < 280.0 { "" } else { main };
            let bw = if main.is_empty() { 44.0 } else { ui.button_width("play", main) };
            let b = r(c.right() - bw - 12.0, y + 17.0, bw, H_CTRL);
            let (play, hit) = (ui.tap(b), ui.tap(c));
            ui.wall_panel(c);
            if ui.held(c) {
                ui.fill(c, R_OVER, t.hover);
            }
            self.app_icon(ui, &a.id, &a.name, r(x + 12.0, y + 14.0, 44.0, 44.0));
            ui.label_fit(&a.name, x + 68.0, y + 33.0, T_BODY, Semibold, t.text, b.x - x - 76.0);
            let (s, col) = self.app_status(a, t.bad);
            ui.label_fit(&s, x + 68.0, y + 51.0, T_SMALL, Regular, col.unwrap_or(t.text2), b.x - x - 76.0);
            ui.button(b, "play", main, Kind::Primary);
            if play {
                self.launch(ui, &a.id);
            } else if hit {
                self.go(Page::App(a.id.clone()));
            }
            y += 72.0 + gap;
        } else if last.is_none() && set.add_card {
            let ch = if low { 98.0 } else { 112.0 };
            let c = r(x, y, w, ch);
            ui.wall_panel(c);
            let close = r(c.right() - 40.0, y + 2.0, 38.0, 38.0);
            ui.label_fit("Add your first Windows app", x + 16.0, y + if low { 22.0 } else { 27.0 }, T_BODY, Semibold, t.text, w - 60.0);
            ui.label_fit("Pick an EXE, MSI or ZIP file", x + 16.0, y + if low { 39.0 } else { 45.0 }, T_SMALL, Regular, t.text2, w - 60.0);
            if ui.button(r(x + 14.0, y + ch - H_CTRL - if low { 10.0 } else { 14.0 }, w - 28.0, H_CTRL), "folder", "Choose file", Kind::Primary) {
                self.cmds.push(HostCmd::PickFile(Pick::Program));
            }
            if ui.icon_button(close, "close", false, t.text2) {
                self.desk_set(|d| d.add_card = false);
                ui.toast("Hidden. Settings > Desktop brings it back", true);
            }
            y += ch + gap;
        }
        let rows = [set.wine, set.graphics, set.storage];
        if rows.contains(&true) {
            y = self.system_panel(ui, x, y, w, rows, if low { 38.0 } else { 44.0 }) + gap;
        }
        if side && set.activity && !snap.state.activity.is_empty() {
            let n = snap.state.activity.len().min(4) as f32;
            ui.wall_panel(r(x, y, w, n * 42.0 + 44.0));
            ui.label("Recent activity", x + 16.0, y + 27.0, T_BODY, Semibold, t.text);
            y = self.activity(ui, x, y + 40.0, w, 4) + 8.0;
        }
        y
    }
    /// State of Wine, graphics and storage. `show` says which rows appear.
    fn system_panel(&mut self, ui: &mut Ui, x: f32, y: f32, w: f32, show: [bool; 3], rh: f32) -> f32 {
        let t = ui.th;
        let snap = self.snap.clone();
        let missing = self.svc_missing();
        let support = match &snap.state.start_check {
            _ if missing > 0 => (format!("{missing} files missing"), t.bad),
            Some(c) if c.ok => ("Ready".to_string(), t.ok),
            Some(_) => ("Programs do not start".into(), t.bad),
            None => ("Not tested yet".into(), t.warn),
        };
        let (graphics, free) = (snap.device.graphics(), snap.storage.free);
        let wine = format!("Wine {}", install::WINE_VERSION);
        let rows = [
            ("box", 0, wine.as_str(), support, Page::Runtime),
            (
                "speed",
                1,
                "3D graphics",
                match graphics {
                    Graphics::Turnip => ("Vulkan available".into(), t.ok),
                    Graphics::Bridge => ("Phone Vulkan driver".into(), t.warn),
                    Graphics::Software => ("Processor only".into(), t.warn),
                },
                Page::Diagnostics,
            ),
            ("storage", 7, "Storage", (format!("{} free", size_text(free)), if free > 2_000_000_000 { t.ok } else { t.warn }), Page::Files),
        ];
        let h = show.iter().filter(|s| **s).count() as f32 * rh + 8.0;
        ui.wall_panel(r(x, y, w, h));
        for (i, (icon, color, name, (text, c), page)) in rows.into_iter().zip(show).filter(|r| r.1).map(|r| r.0).enumerate() {
            let a = r(x + 4.0, y + 4.0 + i as f32 * rh, w - 8.0, rh);
            let hit = ui.tap(a);
            if ui.held(a) {
                ui.fill(a, R_CTRL, t.hover);
            }
            ui.tile(icon, color, r(a.x + 9.0, a.y + rh / 2.0 - 14.0, 28.0, 28.0));
            ui.label(name, a.x + 48.0, a.y + rh / 2.0 + 5.0, T_BODY - 0.5, Regular, t.text);
            let tw = ui.width(&text, T_SMALL, Regular).min(a.w - 82.0 - ui.width(name, T_BODY - 0.5, Regular));
            ui.label_fit(&text, a.right() - 12.0 - tw, a.y + rh / 2.0 + 4.5, T_SMALL, Regular, t.text2, tw + 1.0);
            ui.fill(r(a.right() - 24.0 - tw, a.y + rh / 2.0 - 3.5, 8.0, 8.0), 4.0, c);
            if hit {
                self.go(page);
            }
        }
        y + h
    }

    // ---- panels above the taskbar ----------------------------------------
    /// Place of a panel that rises from the taskbar. `side` 0 is centred, 1 at the right end.
    fn rising(&self, ui: &mut Ui, key: &str, w: f32, h: f32, side: f32) -> R {
        ui.enabled = true;
        let (sw, sh) = ui.size();
        let v = ui.ease_from(key, 0.0, 1.0);
        let m = if self.tight(ui) { 3.0 } else { 10.0 };
        let end = sh - ui.bottom.max(self.kb) - m;
        let (top, left) = (self.insets[0] + m, self.insets[3] + 10.0);
        let w = w.min(sw - left - self.insets[1] - 10.0);
        let free = sw - self.insets[1] - 10.0 - w - left;
        let h = h.min(end - top);
        let a = r(left + free * (0.5 + side * 0.5), end - h + (1.0 - v) * 40.0, w, h);
        ui.glass_panel(a, 12.0, true);
        a
    }
    pub(crate) fn start_menu(&mut self, ui: &mut Ui) {
        let t = ui.th;
        let sw = ui.size().0;
        if self.tight(ui) {
            return self.start_strip(ui);
        }
        let a = self.rising(ui, "start", 580.0, 640.0, 0.0);
        let (x, w) = (a.x + 18.0, a.w - 36.0);
        let mut q = std::mem::take(&mut self.find);
        // Less around the list on a display that is low.
        let (m, fh) = if a.h < 360.0 { (10.0, 46.0) } else { (18.0, 56.0) };
        ui.search_field("start-search", r(x, a.y + m, w, 42.0), &mut q, "Search apps, settings and tools");
        self.find = q;
        let foot = r(a.x, a.bottom() - fh, a.w, fh);
        let head = m + if m > 12.0 { 52.0 } else { 48.0 };
        let body = r(a.x + 1.0, a.y + head, a.w - 2.0, foot.y - a.y - head);
        let had = ui.clicked();
        let mut y = ui.begin_scroll("start", body);
        if !self.find.trim().is_empty() {
            y = self.results(ui, x, y, w);
        } else {
            y = self.start_pins(ui, x, y, w);
        }
        ui.end_scroll("start", body, y + 8.0);
        // Everything in the body that takes a tap opens something, which ends the menu.
        let mut done = had && !ui.clicked();
        // Footer
        ui.cv.push_clip(foot.scaled(ui.s));
        ui.fill(r(a.x, foot.y - 20.0, a.w, foot.h + 20.0), 12.0, t.text.a(if t.dark { 14 } else { 10 }));
        ui.cv.pop_clip();
        ui.fill(r(a.x, foot.y, a.w, 1.0), 0.0, t.border);
        let fy = foot.y + (fh - 56.0) / 2.0;
        let who = r(x - 6.0, fy + 8.0, 170.0, 40.0);
        if ui.tap(who) {
            self.open_section(9);
            done = true;
        }
        if ui.held(who) {
            ui.fill(who, R_CTRL, t.hover);
        }
        logo(ui, r(x, fy + 14.0, 28.0, 28.0));
        ui.label("WinOS", x + 38.0, fy + 27.0, T_SMALL + 0.5, Semibold, t.text);
        ui.label(&format!("Version {}", env!("CARGO_PKG_VERSION")), x + 38.0, fy + 41.0, T_CAP - 0.5, Regular, t.text2);
        if ui.icon_button(r(foot.right() - 104.0, fy + 8.0, 40.0, 40.0), "settings", false, t.text) {
            self.show(&Page::Settings);
            done = true;
        }
        // Power: leaves WinOS.
        let p = r(foot.right() - 58.0, fy + 8.0, 40.0, 40.0);
        if ui.held(p) {
            ui.fill(p, R_CTRL, t.hover);
        }
        let ((cx, cy), s) = (p.center(), ui.s);
        ui.cv.arc(cx * s, (cy + 1.0) * s, 7.2 * s, 1.5 * s, -0.95, 5.04, t.text);
        ui.fill(r(cx - 0.8, cy - 8.0, 1.6, 8.0), 0.8, t.text);
        if ui.tap(p) {
            self.cmds.push(HostCmd::Leave);
            done = true;
        }
        // A tap beside the menu closes it.
        ui.tap(a);
        if done || ui.tap(r(0.0, 0.0, sw, ui.size().1)) {
            ui.blur();
        } else {
            self.dialog = Some(Dialog::Start);
        }
    }
    /// Whether the keyboard leaves too little room for a menu.
    fn tight(&self, ui: &Ui) -> bool {
        self.kb > 0.0 && ui.size().1 - self.kb - self.insets[0] < 230.0
    }
    /// The Start menu while the keyboard covers most of a low display: the search and, below it, what it finds.
    fn start_strip(&mut self, ui: &mut Ui) {
        let (w, h) = ui.size();
        let a = self.rising(ui, "start-strip", 900.0, 92.0, 0.0);
        let mut q = std::mem::take(&mut self.find);
        ui.search_field("start-search", r(a.x + 8.0, a.y + 5.0, a.w - 16.0, 38.0), &mut q, "Search apps, settings and tools");
        self.find = q;
        let had = ui.clicked();
        let body = r(a.x + 8.0, a.y + 46.0, a.w - 16.0, a.h - 49.0);
        let y = ui.begin_scroll("start-strip", body);
        let end = self.found_strip(ui, body.x, y, body.w);
        ui.end_scroll("start-strip", body, end);
        let done = had && !ui.clicked();
        ui.tap(a);
        if done || ui.tap(r(0.0, 0.0, w, h)) {
            ui.blur();
        } else {
            self.dialog = Some(Dialog::Start);
        }
    }
    fn start_pins(&mut self, ui: &mut Ui, x: f32, mut y: f32, w: f32) -> f32 {
        let t = ui.th;
        let mut apps = self.snap.state.apps.clone();
        apps.sort_by_key(|a| (!a.favorite, std::cmp::Reverse((a.last_run, a.added))));
        ui.label("Pinned", x + 4.0, y + 22.0, T_BODY, Semibold, t.text);
        let lw = ui.button_width("", "All apps");
        if ui.button(r(x + w - lw, y + 2.0, lw, 32.0), "", "All apps", Kind::Secondary) {
            self.go(Page::Apps);
        }
        y += 42.0;
        let cols = (w / 82.0).floor().max(3.0) as usize;
        let sections = [4usize, 2, 3, 5, 6];
        // Two rows of a phone, three of a tablet, with the sections at the end.
        let room = cols * if cols > 5 { 3 } else { 4 };
        let shown = apps.len().min(room - sections.len());
        let n = shown + sections.len();
        let cw = w / cols as f32;
        for i in 0..n {
            let c = r(x + (i % cols) as f32 * cw, y + (i / cols) as f32 * 84.0, cw, 84.0);
            let hit = ui.tap(c);
            if ui.held(c) {
                ui.fill(c.inset(2.0), R_CTRL, t.hover);
            }
            let ic = r(c.x + (cw - 38.0) / 2.0, c.y + 10.0, 38.0, 38.0);
            let text = r(c.x + 3.0, c.y + 56.0, cw - 6.0, 16.0);
            if let Some(a) = apps[..shown].get(i) {
                self.app_icon(ui, &a.id, &a.name, ic);
                ui.label_center(&a.name, text, T_SMALL, Regular, t.text);
                if hit {
                    self.launch(ui, &a.id);
                }
            } else {
                let (p, icon, name) = &NAV[sections[i - shown]];
                ui.section_icon(icon, ic);
                ui.label_center(if *p == Page::Add { "Add app" } else { name }, text, T_SMALL, Regular, t.text);
                if hit {
                    self.show(p);
                }
            }
        }
        y += n.div_ceil(cols) as f32 * 84.0 + 8.0;
        ui.label("Recommended", x + 4.0, y + 20.0, T_BODY, Semibold, t.text);
        y += 32.0;
        apps.retain(|a| a.last_run > 0);
        apps.sort_by_key(|a| std::cmp::Reverse(a.last_run));
        if apps.is_empty() {
            ui.label_fit("Programs that you open appear here", x + 4.0, y + 18.0, T_SMALL, Regular, t.text2, w - 8.0);
            return y + 30.0;
        }
        let cols = if w > 460.0 { 2 } else { 1 };
        let cw = w / cols as f32;
        let n = apps.len().min(if cols == 2 { 6 } else { 3 });
        for (i, a) in apps[..n].iter().enumerate() {
            let c = r(x + (i % cols) as f32 * cw, y + (i / cols) as f32 * 50.0, cw, 50.0);
            let hit = ui.tap(c);
            if ui.held(c) {
                ui.fill(c.inset(1.0), R_CTRL, t.hover);
            }
            self.app_icon(ui, &a.id, &a.name, r(c.x + 8.0, c.y + 9.0, 32.0, 32.0));
            ui.label_fit(&a.name, c.x + 52.0, c.y + 22.0, T_SMALL + 0.5, Semibold, t.text, cw - 60.0);
            ui.label_fit(&ago(a.last_run), c.x + 52.0, c.y + 38.0, T_CAP, Regular, t.text2, cw - 60.0);
            if hit {
                self.go(Page::App(a.id.clone()));
            }
        }
        y + n.div_ceil(cols) as f32 * 50.0
    }
    pub(crate) fn activity_panel(&mut self, ui: &mut Ui) {
        let t = ui.th;
        let n = self.snap.state.activity.len().min(8);
        let sys = if self.snap.ready { 3.0 * 44.0 + 8.0 } else { 0.0 };
        let h = 52.0 + if n == 0 { 40.0 } else { n as f32 * 42.0 } + if sys > 0.0 { sys + 22.0 } else { 12.0 };
        let a = self.rising(ui, "activity", 372.0, h, 1.0);
        let body = a.inset(1.0);
        let had = ui.clicked();
        let mut y = ui.begin_scroll("activity", body);
        ui.label("Notifications", a.x + 18.0, y + 32.0, T_HEAD, Semibold, t.text);
        // The taskbar has no room for the date when it shows names.
        let day = date(&local());
        let dw = ui.width(&day, T_SMALL, Regular);
        ui.label(&day, a.right() - 18.0 - dw, y + 32.0, T_SMALL, Regular, t.text2);
        y += 48.0;
        if n == 0 {
            ui.label("Nothing has happened yet", a.x + 18.0, y + 20.0, T_BODY, Regular, t.text2);
            y += 40.0;
        } else {
            y = self.activity(ui, a.x + 12.0, y, a.w - 24.0, n);
        }
        if sys > 0.0 {
            y = self.system_panel(ui, a.x + 12.0, y + 10.0, a.w - 24.0, [true; 3], 44.0);
        }
        ui.end_scroll("activity", body, y + 10.0);
        let done = had && !ui.clicked();
        ui.tap(a);
        let (w, h) = ui.size();
        if !done && !ui.tap(r(0.0, 0.0, w, h)) {
            self.dialog = Some(Dialog::Activity);
        }
    }
}
