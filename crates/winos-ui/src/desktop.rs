//! The desktop: wallpaper, icons, taskbar, Start menu and the window every section opens in.
use crate::app::{logo, App, Dialog, HostCmd, Page, Pick, NAV};
use crate::canvas::*;
use crate::screens::{ago, size_text};
use crate::text::Weight::{Regular, Semibold};
use crate::ui::*;
use crate::wallpaper;
use winos_runtime::core::model::*;
use winos_runtime::install;

/// Height of the taskbar, and on a phone that lies on its side.
const BAR: f32 = 54.0;
const BAR_LOW: f32 = 46.0;
/// Height of a window's title bar.
const TITLE: f32 = 40.0;
/// Width of one title bar button.
const BTN: f32 = 44.0;
/// Room for the clock at the right end of the taskbar.
const CLOCK: f32 = 72.0;
/// Size of one cell of the icon grid.
const CELL: (f32, f32) = (88.0, 98.0);

fn local() -> libc::tm {
    // SAFETY: `tm` is a plain C structure, and both pointers are valid for the call.
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        tm
    }
}
/// Minutes since 1970; the clock is drawn again when it changes.
pub(crate) fn minute() -> i64 {
    now() as i64 / 60
}
/// The taskbar button a page belongs to.
fn group(p: &Page) -> &Page {
    if matches!(p, Page::App(_)) {
        &Page::Apps
    } else {
        p
    }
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
        let (iw, low) = (w - il - ir, h < 480.0);
        let phone = iw < 600.0;
        let bh = if low { BAR_LOW } else { BAR };
        let bar = r(0.0, h - bh - ib, w, bh + ib);
        ui.bottom = bar.h;
        // The soft keyboard covers the taskbar; windows end above it.
        let room = r(il, it, iw, (h - bar.h.max(self.kb) - it).max(120.0));
        let win = (self.page != Page::Home).then(|| self.place(room, phone, low));
        #[cfg(test)]
        {
            self.win = win;
        }
        self.paint_wall(ui, win);
        ui.enabled = free && self.dialog.is_none();
        // On a phone a window leaves only thin strips of the desktop, so its icons are not drawn.
        if win.is_none() || !phone && !low && !self.max {
            let masks: Vec<R> = std::iter::once(bar).chain(win).collect();
            ui.set_mask(&masks);
            self.desktop(ui, room, phone);
        }
        ui.set_mask(&[bar]);
        if let Some(a) = win {
            self.window(ui, a, room, phone);
        }
        ui.set_mask(&[]);
        ui.enabled = free && matches!(self.dialog, None | Some(Dialog::Start | Dialog::Activity));
        self.taskbar(ui, r(bar.x, bar.y, bar.w, bh), bar, phone);
        ui.enabled = free && self.dialog.is_none();
        if running {
            self.job_dialog(ui);
        } else if let Some(d) = self.dialog.take() {
            self.show_dialog(ui, d);
        }
    }

    // ---- window ----------------------------------------------------------
    fn place(&self, room: R, phone: bool, low: bool) -> R {
        if self.max {
            return room;
        }
        if phone || low {
            let m = if low { 6.0 } else { 8.0 };
            return r(room.x + m, room.y + m.min(room.h - 100.0), room.w - 2.0 * m, room.h - 2.0 * m);
        }
        let (w, h) = ((room.w * 0.80).clamp(560.0, 1040.0).min(room.w - 24.0), room.h - 44.0);
        let (x, y) = self.win_at.unwrap_or(((room.w - w) / 2.0, 20.0));
        r(room.x + x.clamp(0.0, room.w - w), room.y + y.clamp(0.0, room.h - h), w, h)
    }
    fn window(&mut self, ui: &mut Ui, a: R, room: R, phone: bool) {
        let t = ui.th;
        let v = ui.ease_from("window", 0.0, 1.0);
        let a = r(a.x, a.y + (1.0 - v) * 26.0, a.w, a.h);
        let (rad, s) = (if self.max { 0.0 } else { R_OVER }, ui.s);
        if !self.max {
            ui.cv.shadow(a.scaled(s), rad * s, 26.0 * s, 10.0 * s, Color(0, 0, 0, 110));
        }
        ui.cv.panel(a.scaled(s), rad * s, t.bg_top, t.bg, 260.0 * s);
        ui.stroke(a, rad, if t.dark { Color(255, 255, 255, 34) } else { Color(0, 0, 0, 50) });
        // Title bar
        let page = self.page.clone();
        let (_, icon, name) = NAV.iter().find(|n| n.0 == *group(&page)).unwrap().clone();
        let mut title = name.to_string();
        let mut x = a.x + 14.0;
        let y = a.y + (TITLE - 20.0) / 2.0;
        if let Page::App(id) = &page {
            title = self.snap.state.app(id).map_or(title, |p| p.name.clone());
            self.app_icon(ui, id, &title, r(x, y, 20.0, 20.0));
        } else {
            ui.section_icon(icon, r(x, y, 20.0, 20.0));
        }
        x += 30.0;
        let right = a.right() - BTN * 3.0 - if self.max { 0.0 } else { 2.0 };
        ui.label_fit(&title, x, a.y + TITLE / 2.0 + 4.5, T_SMALL + 0.5, Regular, t.text, right - x - 8.0);
        for i in 0..3 {
            let b = r(right + i as f32 * BTN, a.y + 1.0, BTN, TITLE - 3.0);
            let (hit, held) = (ui.tap(b), ui.held(b));
            if held {
                ui.fill(b.inset(2.0), R_CTRL, if i == 2 { rgb(0xc42b1c) } else { t.hover });
            }
            let c = if held && i == 2 { rgb(0xffffff) } else { t.text };
            let (cx, cy) = b.center();
            match i {
                0 => ui.fill(r(cx - 5.5, cy - 0.5, 11.0, 1.2), 0.0, c),
                1 if self.max => {
                    ui.stroke(r(cx - 2.5, cy - 5.5, 8.0, 8.0), 2.0, c);
                    ui.fill(r(cx - 5.5, cy - 2.5, 8.0, 8.0), 2.0, t.bg_top);
                    ui.stroke(r(cx - 5.5, cy - 2.5, 8.0, 8.0), 2.0, c);
                }
                1 => ui.stroke(r(cx - 5.5, cy - 5.5, 11.0, 11.0), 2.0, c),
                _ => ui.icon("close", false, cx - 7.0, cy - 7.0, 14.0, c),
            }
            if hit {
                match i {
                    0 => self.minimize(ui),
                    1 => self.max = !self.max,
                    _ => {
                        self.minimize(ui);
                        self.mini = None;
                    }
                }
                return;
            }
        }
        if !phone && !self.max {
            if let Some((dx, dy)) = ui.grab(r(a.x, a.y, right - a.x, TITLE)) {
                self.win_at = Some(((a.x + dx - room.x).clamp(0.0, (room.w - a.w).max(0.0)), (a.y + dy - room.y).clamp(0.0, (room.h - a.h).max(0.0))));
                ui.busy = true;
            }
        }
        // Content
        let area = r(a.x + 1.0, a.y + TITLE, a.w - 2.0, a.h - TITLE - 1.0);
        let y = ui.begin_scroll("page", area);
        let pad = if area.w < 600.0 { 13.0 } else { 26.0 };
        let cw = (area.w - pad * 2.0).min(1080.0);
        // A new page rises into place.
        let key = format!("enter {page:?} {}", page == Page::Settings && self.settings_open);
        let rise = (1.0 - ui.ease_from(&key, 0.0, 1.0)) * 14.0;
        let (x, top) = (area.x + pad, y + 8.0 + rise);
        let end = match page {
            Page::Home | Page::Apps => self.apps(ui, x, top, cw),
            Page::Add => self.add(ui, x, top, cw),
            Page::Runtime => self.runtime(ui, x, top, cw),
            Page::Files => self.files(ui, x, top, cw),
            Page::Settings => self.settings(ui, x, top, cw),
            Page::Diagnostics => self.diagnostics(ui, x, top, cw),
            Page::App(id) => self.app_page(ui, x, top, cw, &id),
        };
        ui.end_scroll("page", area, end - rise + pad);
    }
    /// Puts the window away. Its button in the taskbar brings it back.
    fn minimize(&mut self, ui: &mut Ui) {
        self.mini = Some(std::mem::replace(&mut self.page, Page::Home));
        self.back.clear();
        ui.blur();
    }

    // ---- taskbar ---------------------------------------------------------
    fn taskbar(&mut self, ui: &mut Ui, a: R, whole: R, phone: bool) {
        let t = ui.th;
        ui.glass_fill(whole, 0.0);
        ui.fill(r(a.x, a.y, a.w, 1.0), 0.0, if t.dark { Color(255, 255, 255, 26) } else { Color(255, 255, 255, 150) });
        let (left, right) = (self.insets[3] + 6.0, a.w - self.insets[1] - 6.0);
        let mut pages = if phone { vec![1, 2, 4, 5] } else { vec![1, 2, 3, 4, 5, 6] };
        // A window without a fixed button gets one while it is open.
        let open = self.mini.as_ref().unwrap_or(&self.page);
        pages.extend([3, 6].into_iter().filter(|n| phone && NAV[*n].0 == *open));
        let bw = ((right - left - CLOCK) / (pages.len() + 2) as f32).min(48.0);
        let search = if phone { bw } else { 148.0 };
        let total = bw * (pages.len() + 1) as f32 + search;
        // Centred on the display when the clock leaves room for it.
        let mut x = ((a.w - total) / 2.0).clamp(left, (right - CLOCK - total).max(left));
        if phone {
            x = left + (right - CLOCK - left - total) / 2.0;
        }
        let start = matches!(self.dialog, Some(Dialog::Start));
        let button = |ui: &mut Ui, b: R, on: bool| {
            let hit = ui.tap(b);
            if on || ui.held(b) {
                let i = r(b.x + 2.0, b.y + 5.0, b.w - 4.0, b.h - 10.0);
                ui.fill(i, R_CTRL, if t.dark { Color(255, 255, 255, 26) } else { Color(255, 255, 255, 170) });
                ui.stroke(i, R_CTRL, t.border);
            }
            hit
        };
        let b = r(x, a.y, bw, a.h);
        let hit = button(ui, b, start && self.find.is_empty());
        let i = 27.0;
        logo(ui, r(b.x + (bw - i) / 2.0, b.y + (a.h - i) / 2.0, i, i));
        if hit {
            self.find.clear();
            self.dialog = (!start).then_some(Dialog::Start);
            ui.blur();
        }
        x += bw;
        let b = r(x, a.y, search, a.h);
        let hit = if phone {
            let hit = button(ui, b, false);
            ui.icon("search", false, b.x + (bw - I_M) / 2.0, b.y + (a.h - I_M) / 2.0, I_M, t.text);
            hit
        } else {
            let p = r(b.x + 6.0, b.y + (a.h - 34.0) / 2.0, search - 12.0, 34.0);
            ui.fill(p, 17.0, if t.dark { Color(255, 255, 255, 22) } else { Color(255, 255, 255, 190) });
            ui.stroke(p, 17.0, t.border);
            ui.icon("search", false, p.x + 13.0, p.y + 9.0, 16.0, t.text);
            ui.label("Search", p.x + 38.0, p.y + 22.0, T_SMALL + 0.5, Regular, t.text);
            ui.tap(b)
        };
        if hit {
            self.find.clear();
            self.dialog = Some(Dialog::Start);
            ui.focus("start-search");
        }
        x += search;
        for n in pages {
            let (p, icon, name) = NAV[n].clone();
            let b = r(x, a.y, bw, a.h);
            let on = *group(&self.page) == p;
            let parked = self.mini.as_ref().is_some_and(|m| *group(m) == p);
            let hit = button(ui, b, on);
            ui.section_icon(icon, r(b.x + (bw - 26.0) / 2.0, b.y + (a.h - 26.0) / 2.0 - 1.0, 26.0, 26.0));
            let v = ui.ease(name, on as u8 as f32);
            if on || parked || v > 0.0 {
                let pw = 6.0 + 11.0 * v;
                ui.fill(r(b.x + (bw - pw) / 2.0, b.bottom() - 8.0, pw, 3.0), 1.5, t.text2.mix(t.accent, v));
            }
            if hit {
                self.dialog = None;
                match self.mini.take() {
                    _ if on => self.minimize(ui),
                    Some(m) if parked => {
                        let open = self.settings_open;
                        self.go(m);
                        self.settings_open = open;
                    }
                    _ => self.go(p),
                }
            }
            x += bw;
        }
        // Clock
        let tm = local();
        let c = r(right - CLOCK + 2.0, a.y, CLOCK, a.h);
        let hit = button(ui, c, matches!(self.dialog, Some(Dialog::Activity)));
        for (k, s) in [format!("{:02}:{:02}", tm.tm_hour, tm.tm_min), format!("{}-{:02}-{:02}", tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday)].iter().enumerate() {
            let w = ui.width(s, T_CAP, Regular);
            ui.label(s, c.right() - 6.0 - w, a.y + a.h / 2.0 - 3.0 + k as f32 * 15.0, T_CAP, Regular, t.text);
        }
        if hit {
            self.dialog = (!matches!(self.dialog, Some(Dialog::Activity))).then_some(Dialog::Activity);
        }
    }

    // ---- desktop ---------------------------------------------------------
    fn desktop(&mut self, ui: &mut Ui, room: R, phone: bool) {
        let y = ui.begin_scroll("desk", room);
        let end = if !self.snap.ready {
            let w = (room.w - 32.0).min(480.0);
            self.setup_card(ui, room.x + (room.w - w) / 2.0, y + 20.0, w)
        } else if phone {
            let y = self.desk_icons(ui, room.x + 8.0, y + 10.0, room.w - 16.0, 0.0);
            self.widgets(ui, room.x + 12.0, y + 6.0, room.w - 24.0, false)
        } else {
            let side = 308.0;
            let a = self.desk_icons(ui, room.x + 10.0, y + 12.0, room.w - side - 40.0, room.h - 20.0);
            a.max(self.widgets(ui, room.right() - side - 16.0, y + 16.0, side, true))
        };
        ui.end_scroll("desk", room, end + 12.0);
    }
    /// Sections and programs as icons. With a `height` they fill columns, else rows of four.
    fn desk_icons(&mut self, ui: &mut Ui, x: f32, y: f32, w: f32, height: f32) -> f32 {
        let mut apps = self.snap.state.apps.clone();
        apps.sort_by_key(|a| (!a.favorite, std::cmp::Reverse((a.last_run, a.added))));
        let n = apps.len() + 4;
        let rows = ((height / CELL.1).floor() as usize).max(1);
        let cols = if height > 0.0 { n.div_ceil(rows) } else { (w / CELL.0).floor().max(3.0) as usize };
        let cw = if height > 0.0 { CELL.0 } else { w / cols as f32 };
        for i in 0..n {
            let (c, l) = if height > 0.0 { (i / rows, i % rows) } else { (i % cols, i / cols) };
            let a = r(x + c as f32 * cw, y + l as f32 * CELL.1, cw, CELL.1);
            if !ui.visible(a) {
                continue;
            }
            let hit = ui.tap(a);
            if ui.held(a) {
                ui.fill(a.inset(2.0), R_CTRL, Color(255, 255, 255, 46));
                ui.stroke(a.inset(2.0), R_CTRL, Color(255, 255, 255, 70));
            }
            let ic = r(a.x + (cw - 48.0) / 2.0, a.y + 9.0, 48.0, 48.0);
            let text = r(a.x + 2.0, a.y + 61.0, cw - 4.0, 34.0);
            // Files, Runtime and Diagnostics come first, "Add app" last.
            let section = match i {
                0..=2 => Some(&NAV[[4, 3, 6][i]]),
                _ if i + 1 == n => Some(&NAV[2]),
                _ => None,
            };
            if let Some((p, icon, name)) = section {
                ui.section_icon(icon, ic);
                ui.desk_label(if *p == Page::Add { "Add app" } else { name }, text);
                if hit {
                    self.go(p.clone());
                }
                continue;
            }
            let p = &apps[i - 3];
            self.app_icon(ui, &p.id, &p.name, ic);
            if p.last_error.is_some() || !self.svc.app_exists(p) {
                ui.fill(r(ic.right() - 12.5, ic.y - 4.5, 17.0, 17.0), 8.5, rgb(0xffffff));
                ui.icon("error", true, ic.right() - 12.0, ic.y - 4.0, 16.0, rgb(0xc42b1c));
            }
            ui.desk_label(&p.name, text);
            if hit {
                self.launch(ui, &p.id);
            }
        }
        y + if height > 0.0 { n.min(rows) } else { n.div_ceil(cols) } as f32 * CELL.1
    }
    /// Panels on the desktop: the program used last, the state of the system and recent activity.
    fn widgets(&mut self, ui: &mut Ui, x: f32, mut y: f32, w: f32, log: bool) -> f32 {
        let t = ui.th;
        let snap = self.snap.clone();
        if let Some(a) = snap.state.apps.iter().max_by_key(|a| (a.last_run, a.added)) {
            let c = r(x, y, w, 80.0);
            let main = if a.kind == AppKind::Installer { "Install" } else { "Open" };
            let bw = ui.button_width("play", main);
            let b = r(c.right() - bw - 14.0, y + 21.0, bw, H_CTRL);
            let (play, hit) = (ui.tap(b), ui.tap(c));
            ui.wall_panel(c);
            if ui.held(c) {
                ui.fill(c, R_OVER, t.hover);
            }
            self.app_icon(ui, &a.id, &a.name, r(x + 14.0, y + 16.0, 48.0, 48.0));
            ui.label_fit(&a.name, x + 74.0, y + 37.0, T_BODY, Semibold, t.text, b.x - x - 84.0);
            let (s, col) = self.app_status(a, t.bad);
            ui.label_fit(&s, x + 74.0, y + 56.0, T_SMALL, Regular, col.unwrap_or(t.text2), b.x - x - 84.0);
            ui.button(b, "play", main, Kind::Primary);
            if play {
                self.launch(ui, &a.id);
            } else if hit {
                self.go(Page::App(a.id.clone()));
            }
            y += 90.0;
        } else {
            let c = r(x, y, w, 128.0);
            ui.wall_panel(c);
            ui.label_center("Add your first Windows app", r(x + 12.0, y + 14.0, w - 24.0, 24.0), T_HEAD, Semibold, t.text);
            ui.label_center("Pick an EXE, MSI or ZIP file from your phone", r(x + 12.0, y + 38.0, w - 24.0, 22.0), T_SMALL, Regular, t.text2);
            if ui.button(r(x + w / 2.0 - 80.0, y + 74.0, 160.0, H_CTRL), "folder", "Choose file", Kind::Primary) {
                self.cmds.push(HostCmd::PickFile(Pick::Program));
            }
            y += 138.0;
        }
        y = self.system_panel(ui, x, y, w) + 10.0;
        if log && !snap.state.activity.is_empty() {
            let n = snap.state.activity.len().min(4) as f32;
            ui.wall_panel(r(x, y, w, n * 42.0 + 44.0));
            ui.label("Recent activity", x + 16.0, y + 27.0, T_BODY, Semibold, t.text);
            y = self.activity(ui, x, y + 40.0, w, 4) + 10.0;
        }
        y
    }
    fn system_panel(&mut self, ui: &mut Ui, x: f32, y: f32, w: f32) -> f32 {
        let t = ui.th;
        let snap = self.snap.clone();
        let missing = self.svc_missing();
        let support = match &snap.state.start_check {
            _ if missing > 0 => (format!("{missing} files missing"), t.bad),
            Some(c) if c.ok => ("Ready".to_string(), t.ok),
            Some(_) => ("Programs do not start".into(), t.bad),
            None => ("Not tested yet".into(), t.warn),
        };
        let (turnip, free) = (snap.device.turnip(), snap.storage.free);
        let wine = format!("Wine {}", install::WINE_VERSION);
        let rows = [
            ("box", 0, wine.as_str(), support, Page::Runtime),
            ("speed", 1, "3D graphics", if turnip { ("Vulkan available".into(), t.ok) } else { ("Not available".into(), t.warn) }, Page::Diagnostics),
            ("storage", 7, "Storage", (format!("{} free", size_text(free)), if free > 2_000_000_000 { t.ok } else { t.warn }), Page::Files),
        ];
        ui.wall_panel(r(x, y, w, 3.0 * 46.0 + 8.0));
        for (i, (icon, color, name, (text, c), page)) in rows.into_iter().enumerate() {
            let a = r(x + 4.0, y + 4.0 + i as f32 * 46.0, w - 8.0, 46.0);
            let hit = ui.tap(a);
            if ui.held(a) {
                ui.fill(a, R_CTRL, t.hover);
            }
            ui.tile(icon, color, r(a.x + 10.0, a.y + 9.0, 28.0, 28.0));
            ui.label(name, a.x + 50.0, a.y + 28.0, T_BODY - 0.5, Regular, t.text);
            let tw = ui.width(&text, T_SMALL, Regular).min(a.w - 160.0);
            ui.label_fit(&text, a.right() - 12.0 - tw, a.y + 27.5, T_SMALL, Regular, t.text2, tw + 1.0);
            ui.fill(r(a.right() - 26.0 - tw, a.y + 19.5, 8.0, 8.0), 4.0, c);
            if hit {
                self.go(page);
            }
        }
        y + 3.0 * 46.0 + 8.0
    }

    // ---- panels above the taskbar ----------------------------------------
    /// Place of a panel that rises from the taskbar. `side` 0 is centred, 1 at the right end.
    fn rising(&self, ui: &mut Ui, key: &str, w: f32, h: f32, side: f32) -> R {
        ui.enabled = true;
        let (sw, sh) = ui.size();
        let v = ui.ease_from(key, 0.0, 1.0);
        let end = sh - ui.bottom.max(self.kb) - 10.0;
        let (top, left) = (self.insets[0] + 10.0, self.insets[3] + 10.0);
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
        let a = self.rising(ui, "start", 580.0, 640.0, 0.0);
        let (x, w) = (a.x + 18.0, a.w - 36.0);
        let mut q = std::mem::take(&mut self.find);
        ui.search_field("start-search", r(x, a.y + 18.0, w, 42.0), &mut q, "Search apps, settings and tools");
        self.find = q;
        let foot = r(a.x, a.bottom() - 56.0, a.w, 56.0);
        let body = r(a.x + 1.0, a.y + 70.0, a.w - 2.0, foot.y - a.y - 70.0);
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
        let who = r(x - 6.0, foot.y + 8.0, 170.0, 40.0);
        if ui.tap(who) {
            self.open_section(9);
            done = true;
        }
        if ui.held(who) {
            ui.fill(who, R_CTRL, t.hover);
        }
        logo(ui, r(x, foot.y + 14.0, 28.0, 28.0));
        ui.label("WinOS", x + 38.0, foot.y + 27.0, T_SMALL + 0.5, Semibold, t.text);
        ui.label(&format!("Version {}", env!("CARGO_PKG_VERSION")), x + 38.0, foot.y + 41.0, T_CAP - 0.5, Regular, t.text2);
        if ui.icon_button(r(foot.right() - 104.0, foot.y + 8.0, 40.0, 40.0), "settings", false, t.text) {
            self.go(Page::Settings);
            done = true;
        }
        // Power: leaves WinOS.
        let p = r(foot.right() - 58.0, foot.y + 8.0, 40.0, 40.0);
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
                    self.go(p.clone());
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
        let sys = if self.snap.ready { 3.0 * 46.0 + 8.0 } else { 0.0 };
        let h = 52.0 + if n == 0 { 40.0 } else { n as f32 * 42.0 } + if sys > 0.0 { sys + 22.0 } else { 12.0 };
        let a = self.rising(ui, "activity", 372.0, h, 1.0);
        let body = a.inset(1.0);
        let had = ui.clicked();
        let mut y = ui.begin_scroll("activity", body);
        ui.label("Notifications", a.x + 18.0, y + 32.0, T_HEAD, Semibold, t.text);
        y += 48.0;
        if n == 0 {
            ui.label("Nothing has happened yet", a.x + 18.0, y + 20.0, T_BODY, Regular, t.text2);
            y += 40.0;
        } else {
            y = self.activity(ui, a.x + 12.0, y, a.w - 24.0, n);
        }
        if sys > 0.0 {
            y = self.system_panel(ui, a.x + 12.0, y + 10.0, a.w - 24.0);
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
