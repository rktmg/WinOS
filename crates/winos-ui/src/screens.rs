//! The seven sections and the app details page. Each draws at `(x, y)` and returns its bottom edge.
use crate::app::{letter_icon, logo, Act, App, Dialog, HostCmd, Page, Pick, NAV};
use crate::canvas::*;
use crate::personalize::DESKTOP;
use crate::text::Weight::{Regular, Semibold};
use crate::ui::*;
use crate::windows::scroll_key;
use std::path::{Path, PathBuf};
use winos_runtime::core::model::*;
use winos_runtime::environment::{resolve_directx, windows_path};
use winos_runtime::install;
use winos_runtime::probe::Graphics;
use winos_runtime::service::Draft;

pub(crate) fn size_text(b: u64) -> String {
    match b {
        0..1_000_000 => format!("{} KB", b.div_ceil(1000)),
        1_000_000..1_000_000_000 => format!("{:.0} MB", b as f64 / 1e6),
        _ => format!("{:.1} GB", b as f64 / 1e9),
    }
}
pub(crate) fn ago(t: u64) -> String {
    let s = now().saturating_sub(t);
    let unit = |n: u64, u: &str| format!("{n} {u}{} ago", if n == 1 { "" } else { "s" });
    match s {
        _ if t == 0 => "Never opened".into(),
        0..60 => "Just now".into(),
        60..3600 => unit(s / 60, "minute"),
        3600..86400 => unit(s / 3600, "hour"),
        _ => unit(s / 86400, "day"),
    }
}
pub(crate) fn labels<T: Copy>(all: &[T], f: impl Fn(T) -> &'static str) -> Vec<&'static str> {
    all.iter().map(|x| f(*x)).collect()
}
pub(crate) fn at<T: PartialEq>(all: &[T], v: &T) -> usize {
    all.iter().position(|x| x == v).unwrap_or(0)
}
/// Heading of a page. On a low display the title bar has to do.
fn head(ui: &mut Ui, x: f32, y: f32, w: f32, s: &str) -> f32 {
    if ui.compact {
        return y + 4.0;
    }
    ui.label_fit(s, x, y + 27.0, T_TITLE, Semibold, ui.th.text, w);
    y + 46.0
}
pub(crate) fn group(ui: &mut Ui, x: f32, y: f32, s: &str) -> f32 {
    ui.label(s, x + 2.0, y + 18.0, T_BODY, Semibold, ui.th.text);
    y + 30.0
}
/// Windows tools that WinOS can open.
const TOOLS: [(&str, usize, &str, &[&str]); 7] = [
    ("wrench", 3, "Uninstall programs", &["uninstaller"]),
    ("settings", 6, "Wine settings", &["winecfg"]),
    ("list", 1, "Registry editor", &["regedit"]),
    ("folder", 7, "File explorer", &["winefile"]),
    ("pulse", 4, "Task manager", &["taskmgr"]),
    ("doc", 0, "Notepad", &["notepad"]),
    ("window", 6, "Command prompt", &["wineconsole", "cmd"]),
];
/// Settings categories: icon, tile colour, name, content.
const CATEGORIES: [(&str, usize, &str, &str); 11] = [
    ("brush", 5, "Appearance", "Theme, list, Windows app look"),
    ("apps", 0, "Applications", "Sorting, screen stays on"),
    ("runtime", 2, "Runtime", "Wine, Box64, environments"),
    ("image", 1, "Graphics", "Screen size, Direct3D"),
    ("speaker", 3, "Audio", "Sound, delay"),
    ("cursor", 0, "Input", "Touch, pointer, controls"),
    ("storage", 7, "Storage", "Temporary files, backups"),
    ("speed", 4, "Performance", "CPU preset, synchronization"),
    ("tune", 6, "Advanced", "Log, variables, DLL overrides"),
    ("info", 2, "About WinOS", "Version, licenses"),
    ("home", 0, "Desktop", "Icons, Dashboard, taskbar, layout"),
];
/// Order in the list. The numbers of the categories stay as they were.
const ORDER: [usize; 11] = [0, DESKTOP, 1, 2, 3, 4, 5, 6, 7, 8, 9];

impl App {
    /// Matches of the search in the Start menu: programs, sections, settings and Windows tools.
    pub(crate) fn results(&mut self, ui: &mut Ui, x: f32, mut y: f32, w: f32) -> f32 {
        let t = ui.th;
        let q = self.find.trim().to_lowercase();
        let has = |s: &str| s.to_lowercase().contains(&q);
        let apps: Vec<App_> = self.snap.state.apps.iter().filter(|a| has(&a.name) || has(&a.publisher)).take(8).cloned().collect();
        let mut found = !apps.is_empty();
        let row = |ui: &mut Ui, y: f32, name: &str, sub: &str| {
            let c = r(x, y, w, 56.0);
            let hit = ui.tap_card(c);
            ui.label_fit(name, x + 62.0, y + 25.0, T_BODY, Semibold, t.text, w - 110.0);
            ui.label_fit(sub, x + 62.0, y + 43.0, T_SMALL, Regular, t.text2, w - 110.0);
            ui.icon("right", false, c.right() - 30.0, y + 20.0, 16.0, t.text2);
            hit
        };
        if found {
            y = group(ui, x, y, "Apps");
            for a in &apps {
                let sub = self.app_status(a, t.bad).0;
                if row(ui, y, &a.name, &sub) {
                    self.go(Page::App(a.id.clone()));
                }
                self.app_icon(ui, &a.id, &a.name, r(x + 14.0, y + 11.0, 34.0, 34.0));
                y += 56.0 + GAP_ROW;
            }
            y += 6.0;
        }
        let pages: Vec<_> = NAV.iter().filter(|n| n.0 != Page::Home && has(n.2)).collect();
        let sections: Vec<usize> = (0..CATEGORIES.len()).filter(|&i| has(CATEGORIES[i].2) || has(CATEGORIES[i].3)).collect();
        if !pages.is_empty() || !sections.is_empty() {
            found = true;
            y = group(ui, x, y, "WinOS");
            for n in pages {
                if row(ui, y, n.2, "Section") {
                    self.go(n.0.clone());
                }
                let color = [("runtime", 2), ("pulse", 4), ("settings", 6), ("folder", 7)].iter().find(|c| c.0 == n.1).map_or(0, |c| c.1);
                ui.tile(n.1, color, r(x + 14.0, y + 11.0, 34.0, 34.0));
                y += 56.0 + GAP_ROW;
            }
            for i in sections {
                let (icon, color, name, sub) = CATEGORIES[i];
                if row(ui, y, name, &format!("Settings: {sub}")) {
                    self.open_section(i);
                }
                ui.tile(icon, color, r(x + 14.0, y + 11.0, 34.0, 34.0));
                y += 56.0 + GAP_ROW;
            }
            y += 6.0;
        }
        let tools: Vec<_> = TOOLS.iter().filter(|n| has(n.2)).collect();
        if !tools.is_empty() {
            found = true;
            y = group(ui, x, y, "Windows tools");
            for (icon, color, name, argv) in tools {
                if row(ui, y, name, "Opens in Windows") {
                    self.tool(ui, name, DEFAULT_ENV, argv);
                }
                ui.tile(icon, *color, r(x + 14.0, y + 11.0, 34.0, 34.0));
                y += 56.0 + GAP_ROW;
            }
        }
        if !found {
            ui.icon("search", false, x + w / 2.0 - 16.0, y + 34.0, 32.0, t.text2);
            ui.label_center("Nothing found", r(x, y + 78.0, w, 24.0), T_HEAD, Semibold, t.text2);
            y += 120.0;
        }
        y
    }
    /// The same matches as small buttons, for the short strip above the keyboard of a phone on its side.
    /// Without a search it offers programs and sections.
    pub(crate) fn found_strip(&mut self, ui: &mut Ui, x: f32, y: f32, w: f32) -> f32 {
        let q = self.find.trim().to_lowercase();
        let has = |s: &str| s.to_lowercase().contains(&q);
        #[derive(Clone)]
        enum To {
            Key(String),
            Section(usize),
            Tool(usize),
        }
        let mut l: Vec<To> = vec![];
        let mut apps: Vec<&App_> = self.snap.state.apps.iter().filter(|a| has(&a.name) || has(&a.publisher)).collect();
        apps.sort_by_key(|a| std::cmp::Reverse((a.favorite, a.last_run)));
        l.extend(apps.iter().take(9).map(|a| To::Key(format!("app:{}", a.id))));
        l.extend(NAV.iter().filter(|n| n.0 != Page::Home && has(n.2)).map(|n| To::Key(crate::app::page_key(&n.0).into())));
        if !q.is_empty() {
            l.extend((0..CATEGORIES.len()).filter(|&i| has(CATEGORIES[i].2) || has(CATEGORIES[i].3)).map(To::Section));
            l.extend((0..TOOLS.len()).filter(|&i| has(TOOLS[i].2)).map(To::Tool));
        }
        let t = ui.th;
        if l.is_empty() {
            ui.label("Nothing found", x + 8.0, y + 26.0, T_BODY, Regular, t.text2);
            return y + 42.0;
        }
        let cols = (w / 190.0).floor().max(1.0) as usize;
        let cw = w / cols as f32;
        for (i, to) in l.iter().enumerate() {
            let c = r(x + (i % cols) as f32 * cw, y + (i / cols) as f32 * 43.0, cw, 43.0);
            let hit = ui.tap(c);
            let b = r(c.x + 2.0, c.y + 1.0, cw - 4.0, 41.0);
            ui.fill(b, R_CTRL, if ui.held(c) { t.hover } else { t.text.a(10) });
            let ic = r(b.x + 8.0, b.y + 7.5, 26.0, 26.0);
            let name = match to {
                To::Key(k) => {
                    self.key_icon(ui, k, ic);
                    let app = key_app(k).and_then(|id| self.snap.state.app(id)).map(|a| a.name.clone());
                    app.unwrap_or_else(|| self.shortcut_name(k))
                }
                To::Section(i) => {
                    ui.tile(CATEGORIES[*i].0, CATEGORIES[*i].1, ic);
                    CATEGORIES[*i].2.to_string()
                }
                To::Tool(i) => {
                    ui.tile(TOOLS[*i].0, TOOLS[*i].1, ic);
                    TOOLS[*i].2.to_string()
                }
            };
            ui.label_fit(&name, b.x + 42.0, b.y + 26.0, T_BODY - 0.5, Regular, t.text, b.w - 48.0);
            if hit {
                match to {
                    To::Key(k) => match key_app(k) {
                        Some(id) => self.go(Page::App(id.into())),
                        None => self.open_key(ui, k),
                    },
                    To::Section(i) => self.open_section(*i),
                    To::Tool(i) => self.tool(ui, TOOLS[*i].2, DEFAULT_ENV, TOOLS[*i].3),
                }
            }
        }
        y + l.len().div_ceil(cols) as f32 * 43.0
    }
    pub(crate) fn activity(&mut self, ui: &mut Ui, x: f32, y: f32, w: f32, n: usize) -> f32 {
        let l: Vec<_> = self.snap.state.activity.iter().take(n).cloned().collect();
        let h = l.len() as f32 * 42.0;
        ui.card(r(x, y, w, h));
        let t = ui.th;
        for (i, a) in l.iter().enumerate() {
            let ly = y + i as f32 * 42.0;
            if i > 0 {
                ui.fill(r(x + 48.0, ly, w - 48.0, 1.0), 0.0, t.border);
            }
            ui.icon(if a.ok { "check" } else { "error" }, true, x + 16.0, ly + 12.0, I_S, if a.ok { t.ok } else { t.bad });
            let when = ago(a.time);
            let ww = ui.width(&when, T_CAP, Regular);
            ui.label(&when, x + w - 14.0 - ww, ly + 25.0, T_CAP, Regular, t.text2);
            ui.label_fit(&a.text, x + 48.0, ly + 26.0, T_BODY - 0.5, Regular, t.text, w - 74.0 - ww);
        }
        y + h
    }
    pub(crate) fn setup_card(&mut self, ui: &mut Ui, x: f32, y: f32, w: f32) -> f32 {
        let t = ui.th;
        let text = "WinOS needs to unpack Wine, Box64 and the system libraries once. They are included in the app, so no download is needed. This uses about 750 MB.";
        let arm = self.snap.device.arch == "aarch64" || cfg!(not(target_os = "android"));
        let w = w.min(560.0);
        let th = ui.para_height(text, w - 48.0, T_BODY);
        let steps = ["Unpack the Windows files", "Prepare drive C:", "Open a test program"];
        let art = 112.0;
        let warn = if arm { 0.0 } else { 74.0 };
        let h = art + 60.0 + th + steps.len() as f32 * 30.0 + 86.0 + warn;
        ui.card(r(x, y, w, h));
        // Header artwork: overlapping window shapes on a colour change.
        let top = r(x, y, w, art);
        ui.cv.push_clip(top.scaled(ui.s));
        ui.cv.gradient(r(x, y, w, art + 20.0).scaled(ui.s), RADIUS * ui.s, rgb(0x2aa6cf), rgb(0x0b4d9c));
        for (dx, dy, k, a) in [(0.66, 0.42, 1.25, 26), (0.80, 0.10, 1.0, 34), (0.52, 0.72, 0.8, 26)] {
            let p = r(x + w * dx, y + art * dy, 112.0 * k, 78.0 * k);
            ui.fill(p, 10.0, Color(255, 255, 255, a));
            ui.fill(r(p.x, p.y + 14.0 * k, p.w, 1.0), 0.0, Color(255, 255, 255, 50));
        }
        ui.cv.pop_clip();
        logo(ui, r(x + 24.0, y + 30.0, 52.0, 52.0));
        ui.label("Set up Windows support", x + 24.0, y + art + 38.0, T_SUB, Semibold, t.text);
        let mut cy = y + art + 48.0;
        cy += ui.para(text, x + 24.0, cy, w - 48.0, T_BODY, t.text2) + 14.0;
        for (i, s) in steps.iter().enumerate() {
            ui.fill(r(x + 24.0, cy, 22.0, 22.0), 11.0, t.soft);
            ui.label_center(&(i + 1).to_string(), r(x + 24.0, cy, 22.0, 22.0), T_SMALL, Semibold, t.accent);
            ui.label_fit(s, x + 56.0, cy + 16.0, T_BODY, Regular, t.text, w - 80.0);
            cy += 30.0;
        }
        if !arm {
            ui.info_bar(x + 24.0, cy + 4.0, w - 48.0, "error", t.bad, "This device is not 64-bit ARM, so Windows apps cannot run on it.");
        }
        if ui.button_on(r(x + 24.0, y + h - 60.0, 160.0, 40.0), "download", "Set up now", Kind::Primary, arm) {
            let r = self.svc.install_runtime();
            self.check(ui, r);
        }
        y + h
    }

    // ---- Applications ----------------------------------------------------
    /// Everything that can be done with a program, for its menu.
    fn app_menu(&mut self, ui: &mut Ui, a: &App_, at: R) {
        let main = if a.kind == AppKind::Installer { "Install" } else { "Open" };
        let items: Vec<(String, bool)> = [main, "Details", "Rename", "Add to home screen", "Change icon", "Remove from library"].iter().map(|s| (s.to_string(), false)).collect();
        match ui.menu_button(&format!("app-{}", a.id), at, "more", &items) {
            Some(0) => self.launch(ui, &a.id),
            Some(1) => self.go(Page::App(a.id.clone())),
            Some(2) => self.dialog = Some(Dialog::Rename { id: a.id.clone(), name: a.name.clone() }),
            Some(3) => self.cmds.push(HostCmd::Shortcut { id: a.id.clone(), name: a.name.clone() }),
            Some(4) => self.cmds.push(HostCmd::PickFile(Pick::Icon(a.id.clone()))),
            Some(5) => self.ask_remove(a),
            _ => {}
        }
    }
    fn ask_remove(&mut self, a: &App_) {
        self.dialog = Some(Dialog::Confirm {
            title: format!("Remove {}?", a.name),
            body: "The app leaves your library. Its files and saved data stay in the environment. To uninstall it completely, open Runtime and use Uninstall programs first."
                .into(),
            yes: "Remove".into(),
            act: Act::RemoveApp(a.id.clone()),
        });
    }
    /// Grid of app cards.
    fn tiles(&mut self, ui: &mut Ui, x: f32, y: f32, w: f32, apps: &[App_]) -> f32 {
        let t = ui.th;
        let cols = ((w + GAP) / 168.0).floor().max(2.0);
        let cw = (w - GAP * (cols - 1.0)) / cols;
        let ch = 178.0;
        for (i, a) in apps.iter().enumerate() {
            let c = r(x + (i as f32 % cols) * (cw + GAP), y + (i as f32 / cols).floor() * (ch + GAP), cw, ch);
            if !ui.visible(c) {
                continue;
            }
            let star = r(c.right() - 42.0, c.y + 4.0, 38.0, 38.0);
            let more = r(c.right() - 48.0, c.bottom() - 48.0, 38.0, 36.0);
            let play = r(c.x + 12.0, c.bottom() - 48.0, cw - 66.0, 36.0);
            let (fav, go, menu) = (ui.tap(star), ui.tap(play), ui.held(more));
            // The menu button is asked for its tap before the card, and drawn on top of it.
            let hit = !ui.touches(more) && ui.tap(c);
            ui.card(c);
            if ui.held(c) && !menu {
                ui.fill(c, RADIUS, t.hover);
            }
            if hit {
                self.go(Page::App(a.id.clone()));
            }
            self.app_icon(ui, &a.id, &a.name, r(c.x + 14.0, c.y + 14.0, 50.0, 50.0));
            ui.icon("star", a.favorite, star.x + 9.0, star.y + 9.0, 20.0, if a.favorite { TILES[7][0] } else { t.text2 });
            ui.label_fit(&a.name, c.x + 14.0, c.y + 88.0, T_BODY, Semibold, t.text, cw - 28.0);
            let (sub, col) = self.app_status(a, t.bad);
            ui.label_fit(&sub, c.x + 14.0, c.y + 108.0, T_SMALL, Regular, col.unwrap_or(t.text2), cw - 28.0);
            ui.button(play, "play", if a.kind == AppKind::Installer { "Install" } else { "Open" }, Kind::Secondary);
            self.app_menu(ui, a, more);
            if fav {
                self.svc.update(|s| {
                    if let Some(a) = s.app_mut(&a.id) {
                        a.favorite = !a.favorite;
                    }
                });
            } else if go {
                self.launch(ui, &a.id);
            }
        }
        y + (apps.len() as f32 / cols).ceil() * (ch + GAP)
    }
    pub(crate) fn app_status(&self, a: &App_, bad: Color) -> (String, Option<Color>) {
        if !self.svc.app_exists(a) {
            ("File missing".into(), Some(bad))
        } else if a.last_error.is_some() {
            ("Last start failed".into(), Some(bad))
        } else {
            (format!("{} · {}", if a.arch.is_empty() { a.kind.label() } else { &a.arch }, ago(a.last_run)), None)
        }
    }
    pub(crate) fn apps(&mut self, ui: &mut Ui, x: f32, mut y: f32, w: f32) -> f32 {
        let t = ui.th;
        let set = self.snap.state.settings.clone();
        let list = set.list_view;
        // Without a heading the search shares its line with these two buttons.
        let line = if ui.compact { y + 1.0 } else { y - 4.0 };
        if ui.icon_button(r(x + w - 40.0, line, 40.0, 40.0), if list { "grid" } else { "list" }, false, t.text) {
            self.svc.update(|s| s.settings.list_view = !list);
        }
        let sorts: Vec<(String, bool)> = SortBy::ALL.iter().map(|s| (s.label().to_string(), *s == set.sort)).collect();
        if let Some(i) = ui.menu_button("sort", r(x + w - 84.0, line, 40.0, 40.0), "sort", &sorts) {
            self.svc.update(|s| s.settings.sort = SortBy::ALL[i]);
        }
        let names = ["All", "Favorites", "Programs", "Installers"];
        let mut q = std::mem::take(&mut self.search);
        let filter = if ui.compact && w >= 640.0 {
            // One line for everything.
            let f = ui.tabs("filter", x, y, 360.0, &names, self.filter);
            ui.search_field("search", r(x + 370.0, y, w - 462.0, 40.0), &mut q, "Search apps");
            f
        } else {
            y = head(ui, x, y, w - 96.0, "Applications") - if ui.compact { 4.0 } else { 0.0 };
            ui.search_field("search", r(x, y, w - if ui.compact { 92.0 } else { 0.0 }, 42.0), &mut q, "Search apps");
            y += 50.0;
            ui.tabs("filter", x, y, w, &names, self.filter)
        };
        self.search = q;
        if let Some(i) = filter {
            self.filter = i;
        }
        y += 50.0;
        let needle = self.search.to_lowercase();
        let mut l: Vec<App_> = self
            .snap
            .state
            .apps
            .iter()
            .filter(|a| a.name.to_lowercase().contains(&needle) || a.publisher.to_lowercase().contains(&needle))
            .filter(|a| match self.filter {
                1 => a.favorite,
                2 => a.kind == AppKind::Program,
                3 => a.kind == AppKind::Installer,
                _ => true,
            })
            .cloned()
            .collect();
        match set.sort {
            SortBy::Recent => l.sort_by_key(|a| std::cmp::Reverse((a.last_run, a.added))),
            SortBy::Name => l.sort_by_key(|a| a.name.to_lowercase()),
            SortBy::Added => l.sort_by_key(|a| std::cmp::Reverse(a.added)),
        }
        if l.is_empty() {
            let empty = self.snap.state.apps.is_empty();
            let msg = if empty { "Your library is empty" } else { "No app matches" };
            if ui.compact {
                // Beside each other, so the button is in view without scrolling.
                ui.tile(if empty { "apps" } else { "search" }, 0, r(x + 6.0, y + 18.0, 48.0, 48.0));
                ui.label_fit(msg, x + 70.0, y + 38.0, T_HEAD, Semibold, t.text, w - 270.0);
                ui.label_fit(
                    if empty { "Add an EXE, MSI or ZIP file from your phone" } else { "Try another name or filter" },
                    x + 70.0,
                    y + 58.0,
                    T_BODY,
                    Regular,
                    t.text2,
                    w - 270.0,
                );
                if empty && ui.button(r(x + w - 184.0, y + 22.0, 184.0, 40.0), "add", "Add application", Kind::Primary) {
                    self.go(Page::Add);
                }
                return y + 84.0;
            }
            ui.icon(if empty { "apps" } else { "search" }, false, x + w / 2.0 - 18.0, y + 30.0, 36.0, t.text2);
            ui.label_center(msg, r(x, y + 76.0, w, 24.0), T_HEAD, Semibold, t.text2);
            if empty && ui.button(r(x + w / 2.0 - 92.0, y + 114.0, 184.0, 40.0), "add", "Add application", Kind::Primary) {
                self.go(Page::Add);
            }
            return y + 170.0;
        }
        if !list {
            return self.tiles(ui, x, y, w, &l);
        }
        for a in &l {
            let c = r(x, y, w, 64.0);
            let more = r(c.right() - 46.0, y + 13.0, 38.0, 38.0);
            let b = r(more.x - 98.0, y + 14.0, 92.0, 36.0);
            let go = ui.tap(b);
            let hit = !ui.touches(more) && ui.tap(c);
            ui.card(c);
            if hit {
                self.go(Page::App(a.id.clone()));
            }
            if ui.visible(c) {
                if ui.held(c) && !ui.held(more) {
                    ui.fill(c, RADIUS, t.hover);
                }
                self.app_icon(ui, &a.id, &a.name, r(x + 12.0, y + 12.0, 40.0, 40.0));
                ui.label_fit(&a.name, x + 64.0, y + 29.0, T_BODY, Semibold, t.text, b.x - x - 72.0);
                let (s, col) = self.app_status(a, t.bad);
                ui.label_fit(&s, x + 64.0, y + 48.0, T_SMALL, Regular, col.unwrap_or(t.text2), b.x - x - 72.0);
                ui.button(b, "play", if a.kind == AppKind::Installer { "Install" } else { "Open" }, Kind::Secondary);
                self.app_menu(ui, a, more);
            }
            if go {
                self.launch(ui, &a.id);
            }
            y += 64.0 + GAP_ROW;
        }
        y
    }

    // ---- App details -----------------------------------------------------
    pub(crate) fn app_page(&mut self, ui: &mut Ui, x: f32, mut y: f32, w: f32, id: &str) -> f32 {
        let t = ui.th;
        let Some(a) = self.snap.state.app(id).cloned() else {
            self.page = Page::Apps;
            return y;
        };
        if ui.button(r(x - 12.0, y - 8.0, 96.0, H_CTRL), "back", "Back", Kind::Subtle) {
            self.page = Page::Apps;
        }
        y += 38.0;
        let card = r(x, y, w, 162.0);
        ui.card(card);
        let ic = r(x + 18.0, y + 18.0, 68.0, 68.0);
        self.app_icon(ui, id, &a.name, ic);
        // Badge: a tap on the icon changes it.
        ui.fill(r(ic.right() - 17.0, ic.bottom() - 17.0, 24.0, 24.0), 12.0, t.card);
        ui.fill(r(ic.right() - 15.0, ic.bottom() - 15.0, 20.0, 20.0), 10.0, t.soft);
        ui.icon("edit", false, ic.right() - 11.0, ic.bottom() - 11.0, 12.0, t.accent);
        if ui.tap(ic) {
            self.cmds.push(HostCmd::PickFile(Pick::Icon(id.into())));
        }
        ui.label_fit(&a.name, x + 104.0, y + 40.0, T_SUB + 1.0, Semibold, t.text, w - 120.0);
        let by = if a.publisher.is_empty() { a.kind.label().to_string() } else { a.publisher.clone() };
        ui.label_fit(&format!("{by} · {}", ago(a.last_run)), x + 104.0, y + 60.0, T_SMALL, Regular, t.text2, w - 120.0);
        let exists = self.svc.app_exists(&a);
        let (state, c) = if !exists {
            ("File missing", t.bad)
        } else if a.last_error.is_some() {
            ("Last start failed", t.bad)
        } else if a.last_run == 0 {
            ("Not opened yet", t.warn)
        } else {
            ("Available", t.ok)
        };
        ui.status_pill(x + 104.0, y + 68.0, state, c);
        let by = y + 106.0;
        if ui.button_on(r(x + 18.0, by, 130.0, 40.0), "play", if a.kind == AppKind::Installer { "Install" } else { "Open" }, Kind::Primary, exists) {
            self.launch(ui, id);
        }
        if ui.icon_button(r(x + 158.0, by, 40.0, 40.0), "star", a.favorite, if a.favorite { TILES[7][0] } else { t.text }) {
            self.edit(id, |a| a.favorite = !a.favorite);
        }
        let items: Vec<(String, bool)> = ["Add to home screen", "Change icon", "Remove from library"].iter().map(|s| (s.to_string(), false)).collect();
        match ui.menu_button("app-more", r(x + 202.0, by, 40.0, 40.0), "more", &items) {
            Some(0) => self.cmds.push(HostCmd::Shortcut { id: id.into(), name: a.name.clone() }),
            Some(1) => self.cmds.push(HostCmd::PickFile(Pick::Icon(id.into()))),
            Some(2) => self.ask_remove(&a),
            _ => {}
        }
        y += card.h + GAP;
        let note = if !exists { Some("The program file is missing. It may have been moved, deleted or uninstalled.".to_string()) } else { a.last_error.clone() };
        if let Some(n) = note {
            y += ui.info_bar(x, y, w, "error", t.bad, &n) + GAP;
        }
        y = group(ui, x, y, "Program");
        let mut name = a.name.clone();
        let (c, h) = ui.row(x, y, w, "edit", "Name", "", 240.0);
        if ui.text_field("app-name", c, &mut name, "Name") && !name.trim().is_empty() {
            self.edit(id, |a| a.name = name);
        }
        y += h;
        let mut args = a.args.clone();
        let (c, h) = ui.row(x, y, w, "tune", "Launch options", "Text passed to the program when it starts", 240.0);
        if ui.text_field("app-args", c, &mut args, "None") {
            self.edit(id, |a| a.args = args);
        }
        y += h;
        let (_, h) = ui.row(x, y, w, "folder", "Location", &a.path, 0.0);
        y += h;
        let env = self.snap.state.env(&a.env_id).map_or("Missing", |e| &e.name).to_string();
        let (_, h) = ui.row(x, y, w, "box", "Environment", &env, 0.0);
        y += h;
        y = group(ui, x, y + 8.0, "Run settings");
        let mut own = a.config.is_some();
        y += ui.toggle_row(x, y, w, "settings", "Use own settings", "Turn on to change display, graphics and speed for this app only", &mut own);
        if own != a.config.is_some() {
            let base = self.snap.state.settings.run.clone();
            self.edit(id, |a| a.config = own.then_some(base));
        }
        if let Some(cfg) = &a.config {
            let mut c = cfg.clone();
            y = self.graphics_rows(ui, x, y, w, &mut c);
            y = self.audio_rows(ui, x, y, w, &mut c);
            y = self.speed_rows(ui, x, y, w, &mut c);
            y = self.pair_rows(ui, x, y, w, &mut c, Some(id));
            if c != *cfg {
                self.edit(id, |a| a.config = Some(c));
            }
        }
        y
    }
    fn edit(&mut self, id: &str, f: impl FnOnce(&mut App_)) {
        self.svc.update(|s| {
            if let Some(a) = s.app_mut(id) {
                f(a);
            }
        });
        self.snap = self.svc.snapshot();
    }

    // ---- shared configuration rows ---------------------------------------
    /// Width and height typed by the user. Only a supported size is kept in the configuration.
    fn custom_size_rows(&mut self, ui: &mut Ui, x: f32, mut y: f32, w: f32, c: &mut RunConfig) -> f32 {
        let (mut tw, mut th) = self.size_draft.clone().unwrap_or((c.width.to_string(), c.height.to_string()));
        let range = format!("{} to {} pixels", SIZE_MIN.0, SIZE_MAX.0);
        let (a, h) = ui.row(x, y, w, "window", "Width", &range, 120.0);
        ui.text_field("size-w", a, &mut tw, "Width");
        y += h;
        let range = format!("{} to {} pixels", SIZE_MIN.1, SIZE_MAX.1);
        let (a, h) = ui.row(x, y, w, "window", "Height", &range, 120.0);
        ui.text_field("size-h", a, &mut th, "Height");
        y += h;
        match (tw.trim().parse::<i32>(), th.trim().parse::<i32>()) {
            (Ok(nw), Ok(nh)) if size_supported(nw, nh) => {
                (c.width, c.height) = (nw, nh);
            }
            _ => {
                let text = format!("Enter a width from {} to {} and a height from {} to {}", SIZE_MIN.0, SIZE_MAX.0, SIZE_MIN.1, SIZE_MAX.1);
                y += ui.info_bar(x, y, w, "warning", ui.th.warn, &text) + 8.0;
            }
        }
        self.size_draft = Some((tw, th));
        y
    }
    fn graphics_rows(&mut self, ui: &mut Ui, x: f32, mut y: f32, w: f32, c: &mut RunConfig) -> f32 {
        // Mode first. Presets keep their own list, as they always had, and show only in Preset mode.
        let modes = ["Native", "Custom", "Preset"];
        let shown = match c.screen_mode() {
            ScreenMode::Native => 0,
            _ if self.size_custom => 1,
            ScreenMode::Custom => 1,
            ScreenMode::Preset => 2,
        };
        let display = self.svc.display();
        let sub = match shown {
            0 if display.0 > 0 => format!("This phone's screen, {} × {}", display.0.max(display.1), display.0.min(display.1)),
            0 => "This phone's screen, when the program starts".into(),
            1 => "Type your own width and height".into(),
            _ => "Choose one of the fixed sizes below".into(),
        };
        let (a, h) = ui.row(x, y, w, "window", "Screen size", &sub, 190.0);
        if let Some(i) = ui.dropdown("screen-mode", a, &modes, shown) {
            match i {
                0 => {
                    self.size_custom = false;
                    (c.width, c.height) = (0, 0);
                }
                1 => {
                    self.size_custom = true;
                    self.size_draft = None;
                    if c.screen_mode() == ScreenMode::Native {
                        (c.width, c.height) = (1280, 720);
                    }
                }
                _ => {
                    self.size_custom = false;
                    if c.screen_mode() != ScreenMode::Preset {
                        (c.width, c.height) = (1280, 720);
                    }
                }
            }
        }
        y += h;
        match shown {
            0 => {
                let (desk_w, desk_h) = c.desktop_size(display);
                let text = format!("The program starts at {desk_w} × {desk_h}. The picture is scaled to fill the screen");
                y += ui.info_bar(x, y, w, "info", ui.th.accent, &text) + 8.0;
            }
            1 => y = self.custom_size_rows(ui, x, y, w, c),
            _ => {
                let names: Vec<String> = RESOLUTIONS.iter().map(|r| format!("{} × {}", r.0, r.1)).collect();
                let refs: Vec<&str> = names.iter().map(String::as_str).collect();
                let (a, h) = ui.row(x, y, w, "window", "Size", "Smaller sizes run faster. The picture is scaled to fill the screen", 190.0);
                if let Some(i) = ui.dropdown("res", a, &refs, at(RESOLUTIONS, &(c.width, c.height))) {
                    (c.width, c.height) = RESOLUTIONS[i];
                }
                y += h;
            }
        }
        let graphics = self.snap.device.graphics();
        let zink = self.snap.device.zink();
        let sub = match graphics {
            Graphics::Turnip => format!("Automatic uses {}", resolve_directx(DirectX::Auto, graphics).label()),
            Graphics::Bridge => format!("Automatic uses {} with this phone's Vulkan driver. Experimental", resolve_directx(DirectX::Auto, graphics).label()),
            Graphics::Software => "No usable Vulkan driver: Direct3D 9 to 11 is drawn by the processor".into(),
        };
        let (a, h) = ui.row(x, y, w, "speed", "Direct3D", &sub, 250.0);
        // The last entry draws on the processor. It is offered where the phone's own driver might fail.
        let choices = if graphics == Graphics::Bridge { DirectX::ALL } else { &DirectX::ALL[..DirectX::ALL.len() - 1] };
        if let Some(i) = ui.dropdown("dx", a, &labels(choices, DirectX::label), at(choices, &c.directx)) {
            c.directx = DirectX::ALL[i];
        }
        y += h;
        // There is a choice only where the Vulkan driver can run Zink.
        if zink {
            let (a, h) = ui.row(x, y, w, "puzzle", "OpenGL", "Zink draws with the graphics chip and is not tested on phones yet", 250.0);
            if let Some(i) = ui.dropdown("gl", a, &labels(OpenGl::ALL, OpenGl::label), at(OpenGl::ALL, &c.opengl)) {
                c.opengl = OpenGl::ALL[i];
            }
            y += h;
        }
        y
    }
    fn audio_rows(&mut self, ui: &mut Ui, x: f32, mut y: f32, w: f32, c: &mut RunConfig) -> f32 {
        y += ui.toggle_row(x, y, w, "speaker", "Sound", "", &mut c.audio);
        let (a, h) = ui.row(x, y, w, "history", &format!("Sound delay: {} ms", c.audio_latency_ms), "Raise this if sound crackles", 200.0);
        if let Some(v) = ui.slider(a, c.audio_latency_ms, 20, 200, 10) {
            c.audio_latency_ms = v;
        }
        y + h
    }
    fn speed_rows(&mut self, ui: &mut Ui, x: f32, mut y: f32, w: f32, c: &mut RunConfig) -> f32 {
        let (a, h) = ui.row(x, y, w, "runtime", "CPU preset", "Stable fixes crashes. Fast can break some programs", 190.0);
        if let Some(i) = ui.dropdown("cpu", a, &labels(CpuPreset::ALL, CpuPreset::label), at(CpuPreset::ALL, &c.cpu)) {
            c.cpu = CpuPreset::ALL[i];
        }
        y += h;
        y + ui.toggle_row(x, y, w, "link", "Fast synchronization (esync)", "Helps programs with many threads", &mut c.esync)
    }
    fn pair_rows(&mut self, ui: &mut Ui, x: f32, mut y: f32, w: f32, c: &mut RunConfig, app: Option<&str>) -> f32 {
        let t = ui.th;
        for dll in [false, true] {
            let (icon, title, sub) = if dll {
                ("puzzle", "DLL overrides", "Choose between Wine's and the program's own libraries")
            } else {
                ("list", "Environment variables", "For advanced troubleshooting")
            };
            let (a, h) = ui.row(x, y, w, icon, title, sub, 96.0);
            if ui.button(a, "plus", "Add", Kind::Secondary) {
                self.dialog = Some(Dialog::Pair { dll, app: app.map(str::to_string), name: String::new(), value: String::new() });
            }
            y += h;
            let map = if dll { &mut c.dll_overrides } else { &mut c.env };
            for (k, v) in map.clone() {
                let a = r(x + 20.0, y, w - 20.0, 46.0);
                ui.card(a);
                let del = ui.icon_button(r(a.right() - 42.0, y + 3.0, 38.0, 38.0), "delete", false, t.text2);
                if ui.tap(a) {
                    self.dialog = Some(Dialog::Pair { dll, app: app.map(str::to_string), name: k.clone(), value: v.clone() });
                }
                ui.label_fit(&format!("{k} = {v}"), a.x + 16.0, y + 27.0, T_BODY, Regular, t.text, a.w - 70.0);
                if del {
                    map.remove(&k);
                }
                y += 46.0 + GAP_ROW;
            }
        }
        y
    }

    // ---- Add application -------------------------------------------------
    pub(crate) fn add(&mut self, ui: &mut Ui, x: f32, mut y: f32, w: f32) -> f32 {
        let t = ui.th;
        y = head(ui, x, y, w, "Add application");
        if !self.snap.ready {
            return self.setup_card(ui, x, y, w);
        }
        let envs = self.snap.state.envs.clone();
        if let Some(mut d) = self.draft.take() {
            let done = self.add_form(ui, x, &mut y, w, &mut d, &envs);
            if !done {
                self.draft = Some(d);
            }
            return y;
        }
        let a = r(x, y, w, 212.0);
        ui.fill(a, RADIUS, t.card.mix(t.accent, 0.04));
        ui.stroke(a, RADIUS, t.accent.a(90));
        ui.tile("download", 0, r(x + w / 2.0 - 26.0, y + 22.0, 52.0, 52.0));
        ui.label_center("Choose a Windows program", r(x + 12.0, y + 88.0, w - 24.0, 24.0), T_HEAD, Semibold, t.text);
        ui.label_center("EXE, MSI, BAT, or a ZIP with a portable program", r(x + 12.0, y + 112.0, w - 24.0, 22.0), T_BODY, Regular, t.text2);
        if ui.button(r(x + w / 2.0 - 84.0, y + 150.0, 168.0, 40.0), "folder", "Browse files", Kind::Primary) {
            self.cmds.push(HostCmd::PickFile(Pick::Program));
        }
        y += a.h + GAP;
        let names: Vec<&str> = envs.iter().map(|e| e.name.as_str()).collect();
        let (c, h) = ui.row(x, y, w, "box", "Environment", "Where the program is installed. Main is right for most apps", 190.0);
        if let Some(i) = ui.dropdown("add-env", c, &names, envs.iter().position(|e| e.id == self.add_env).unwrap_or(0)) {
            self.add_env = envs[i].id.clone();
        }
        y += h + 6.0;
        // Files imported earlier can be added again without copying.
        let known: Vec<String> = self.snap.state.apps.iter().map(|a| a.path.to_lowercase()).collect();
        let mut files: Vec<PathBuf> = std::fs::read_dir(self.svc.paths.shared()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| program_file(p)).collect();
        files.retain(|f| !known.contains(&windows_path(&self.svc.paths, DEFAULT_ENV, f).unwrap_or_default().to_lowercase()));
        files.sort();
        if !files.is_empty() {
            y = group(ui, x, y + 6.0, "Already imported");
            for f in files.iter().take(12) {
                let c = r(x, y, w, 52.0);
                if ui.tap_card(c) {
                    let env = self.add_env.clone();
                    let r = self.svc.add_existing(f.clone(), &env);
                    self.check(ui, r);
                }
                ui.icon("window", true, x + 16.0, y + 15.0, I_M, t.accent);
                ui.label_fit(&f.file_name().unwrap_or_default().to_string_lossy(), x + 52.0, y + 31.0, T_BODY, Regular, t.text, w - 90.0);
                ui.icon("add", false, c.right() - 36.0, y + 16.0, 20.0, t.text2);
                y += 52.0 + GAP_ROW;
            }
        }
        y
    }
    fn add_form(&mut self, ui: &mut Ui, x: f32, y: &mut f32, w: f32, d: &mut Draft, envs: &[Environment]) -> bool {
        let t = ui.th;
        let a = r(x, *y, w, 92.0);
        ui.card(a);
        let ic = r(x + 16.0, *y + 14.0, 64.0, 64.0);
        let img = d.icon.as_ref().and_then(|i| if i.png.is_empty() { Image::from_rgba(i.w, i.h, &i.rgba) } else { Image::from_png(&i.png) });
        match &img {
            Some(i) => ui.image(i, ic, 8.0),
            None => letter_icon(ui, &d.name, ic),
        }
        let kind = if d.kind == AppKind::Installer { "Installer" } else { "Program" };
        ui.label_fit(&d.name, x + 98.0, *y + 40.0, T_HEAD, Semibold, t.text, w - 114.0);
        let bits = match d.arch.as_str() {
            "x64" => "64-bit",
            "x86" => "32-bit",
            _ => "",
        };
        let sub = [kind, bits, d.publisher.as_str()].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" · ");
        ui.label_fit(&sub, x + 98.0, *y + 62.0, T_SMALL, Regular, t.text2, w - 114.0);
        *y += 104.0;
        if let Some(n) = d.warning.clone() {
            *y += ui.info_bar(x, *y, w, "warning", t.warn, &n) + GAP;
        }
        let (c, h) = ui.row(x, *y, w, "edit", "Name", "", 260.0);
        ui.text_field("draft-name", c, &mut d.name, "Name");
        *y += h;
        let (c, h) = ui.row(x, *y, w, "puzzle", "Type", "Installers add programs to the library when they finish", 170.0);
        if let Some(i) = ui.dropdown("draft-kind", c, &labels(AppKind::ALL, AppKind::label), at(AppKind::ALL, &d.kind)) {
            d.kind = AppKind::ALL[i];
        }
        *y += h;
        let names: Vec<&str> = envs.iter().map(|e| e.name.as_str()).collect();
        let (c, h) = ui.row(x, *y, w, "box", "Environment", "", 190.0);
        if let Some(i) = ui.dropdown("draft-env", c, &names, envs.iter().position(|e| e.id == d.env_id).unwrap_or(0)) {
            d.env_id = envs[i].id.clone();
        }
        *y += h;
        if !d.others.is_empty() {
            let all: Vec<String> = std::iter::once(d.path.clone()).chain(d.others.iter().cloned()).collect();
            let short: Vec<&str> = all.iter().map(|p| p.rsplit('\\').next().unwrap_or(p)).collect();
            let (c, h) = ui.row(x, *y, w, "window", "Program to start", "The ZIP contains several programs", 230.0);
            if let Some(i) = ui.dropdown("draft-exe", c, &short, 0).filter(|i| *i > 0) {
                let p = std::mem::replace(&mut d.path, all[i].clone());
                d.others.retain(|o| *o != d.path);
                d.others.insert(0, p);
            }
            *y += h;
        }
        let (c, h) = ui.row(x, *y, w, "tune", "Launch options", "Optional", 260.0);
        ui.text_field("draft-args", c, &mut d.args, "None");
        *y += h + 8.0;
        let main = if d.kind == AppKind::Installer { "Install now" } else { "Add and open" };
        let ok = !d.name.trim().is_empty();
        let widths = [ui.button_width("play", main), 100.0, 84.0];
        let k = ((w - 16.0) / widths.iter().sum::<f32>()).min(1.0);
        let start = ui.button_on(r(x, *y, widths[0] * k, 42.0), if k < 0.95 { "" } else { "play" }, main, Kind::Primary, ok);
        let add = ui.button_on(r(x + widths[0] * k + 8.0, *y, widths[1] * k, 42.0), "", "Add only", Kind::Secondary, ok);
        let cancel = ui.button(r(x + (widths[0] + widths[1]) * k + 16.0, *y, widths[2] * k, 42.0), "", "Cancel", Kind::Subtle);
        *y += 58.0;
        if start || add {
            let r = self.svc.add_app(d);
            let Some(id) = self.check(ui, r) else { return false };
            self.snap = self.svc.snapshot();
            ui.blur();
            if start {
                self.launch(ui, &id);
            }
            self.go(Page::Apps);
            return true;
        }
        cancel
    }

    // ---- Runtime ---------------------------------------------------------
    pub(crate) fn runtime(&mut self, ui: &mut Ui, x: f32, mut y: f32, w: f32) -> f32 {
        let t = ui.th;
        y = head(ui, x, y, w, "Runtime");
        if !self.snap.ready {
            return self.setup_card(ui, x, y, w);
        }
        let snap = self.snap.clone();
        let miss = self.svc.verify_runtime();
        let dx = resolve_directx(snap.state.settings.run.directx, snap.device.graphics());
        let facts = [
            ("window", 0, "Wine", install::WINE_VERSION.to_string()),
            ("runtime", 2, "Box64", snap.state.settings.box64.clone()),
            ("speed", 1, "Direct3D", dx.label().to_string()),
            (
                "puzzle",
                3,
                "Vulkan",
                match (snap.device.graphics(), &snap.device.vulkan) {
                    (Graphics::Turnip, _) => format!("Turnip {}", install::TURNIP_VERSION),
                    (Graphics::Bridge, Some(v)) => format!("Phone driver {}.{}", v.api.0, v.api.1),
                    _ => "No supported driver".into(),
                },
            ),
            ("speaker", 5, "Sound", if snap.state.settings.run.audio { "On".into() } else { "Off".into() }),
            ("box", 6, "Processor", format!("{} ({} cores)", if snap.device.arch == "aarch64" { "ARM64" } else { snap.device.arch }, snap.device.cores)),
        ];
        let cols = if w > 700.0 { 3 } else { 2 };
        let cw = (w - 8.0 * (cols - 1) as f32) / cols as f32;
        for (i, (icon, color, k, v)) in facts.iter().enumerate() {
            let a = r(x + (i % cols) as f32 * (cw + 8.0), y + (i / cols) as f32 * 82.0, cw, 74.0);
            ui.card(a);
            ui.tile(icon, *color, r(a.x + 12.0, a.y + 11.0, 26.0, 26.0));
            ui.label(k, a.x + 48.0, a.y + 28.0, T_SMALL, Regular, t.text2);
            ui.label_fit(v, a.x + 12.0, a.y + 58.0, T_BODY - 0.5, Semibold, t.text, cw - 20.0);
        }
        y += facts.len().div_ceil(cols) as f32 * 82.0;
        let (c, h) = if miss.is_empty() {
            ui.row(x, y, w, "check", "System files are complete", "", 130.0)
        } else {
            ui.row(x, y, w, "warning", "System files are missing", &miss.join(", "), 130.0)
        };
        if ui.button(c, "refresh", "Reinstall", Kind::Secondary) {
            self.dialog = Some(Dialog::Confirm {
                title: "Reinstall system files?".into(),
                body: "Wine, Box64 and the libraries are unpacked again. Your environments, programs and saved data are kept.".into(),
                yes: "Reinstall".into(),
                act: Act::Reinstall,
            });
        }
        y += h + 10.0;
        // Environments
        if ui.button(r(x + w - 84.0, y - 6.0, 90.0, 36.0), "plus", "New", Kind::Subtle) {
            self.dialog = Some(Dialog::NewEnv(String::new()));
        }
        y = group(ui, x, y, "Environments");
        for e in &snap.state.envs {
            let n = snap.state.apps.iter().filter(|a| a.env_id == e.id).count();
            // Small phones get the drop-down list on a line of its own.
            let narrow = w < 350.0;
            let eh = if narrow { 110.0 } else { 64.0 };
            let c = r(x, y, w, eh);
            let list = if narrow { r(x + 56.0, y + 62.0, w - 72.0, 36.0) } else { r(c.right() - 208.0, y + 14.0, 148.0, 36.0) };
            let tw = if narrow { w - 114.0 } else { w - 272.0 };
            ui.card(c);
            ui.icon("box", false, x + 18.0, y + 21.0, I_M, t.text);
            ui.label_fit(&e.name, x + 56.0, y + 29.0, T_BODY, Semibold, t.text, tw);
            ui.label_fit(&format!("{n} app{}", if n == 1 { "" } else { "s" }), x + 56.0, y + 48.0, T_SMALL, Regular, t.text2, tw);
            let key = format!("win-{}", e.id);
            if let Some(i) = ui.dropdown(&key, list, &labels(WindowsVersion::ALL, WindowsVersion::label), at(WindowsVersion::ALL, &e.windows)) {
                let id = e.id.clone();
                self.svc.update(|s| {
                    s.envs.iter_mut().filter(|e| e.id == id).for_each(|e| e.windows = WindowsVersion::ALL[i]);
                });
            }
            let mut items = vec![("Back up".to_string(), false), ("Export registry".into(), false), ("Reset".into(), false)];
            if e.id != DEFAULT_ENV {
                items.push(("Delete".into(), false));
            }
            let warn = "All programs, documents and settings on drive C: of this environment are deleted. Files on drive D: are kept. This cannot be undone.";
            match ui.menu_button(&format!("env-{}", e.id), r(c.right() - 50.0, y + 12.0, 40.0, 40.0), "more", &items) {
                Some(0) => {
                    let r = self.svc.backup_env(&e.id);
                    self.check(ui, r);
                }
                Some(1) => {
                    let r = self.svc.export_registry(&e.id, "HKEY_CURRENT_USER");
                    self.check(ui, r);
                }
                Some(2) => self.ask_reset(&e.id, &e.name),
                Some(3) => self.dialog = Some(Dialog::Confirm { title: format!("Delete {}?", e.name), body: warn.into(), yes: "Delete".into(), act: Act::DeleteEnv(e.id.clone()) }),
                _ => {}
            }
            y += eh + GAP_ROW;
        }
        let (c, h) = ui.row(x, y, w, "archive", "Restore a backup", "Adds the backup as a new environment", 110.0);
        if ui.button(c, "", "Choose", Kind::Secondary) {
            self.cmds.push(HostCmd::PickFile(Pick::Backup));
        }
        y += h + 8.0;
        // Tools
        y = group(ui, x, y, "Windows tools");
        let cols = if w > 700.0 { 3 } else { 2 };
        let cw = (w - 8.0 * (cols - 1) as f32) / cols as f32;
        for (i, (icon, color, name, argv)) in TOOLS.iter().enumerate() {
            let a = r(x + (i % cols) as f32 * (cw + 8.0), y + (i / cols) as f32 * 62.0, cw, 54.0);
            if ui.tap_card(a) {
                self.tool(ui, name, DEFAULT_ENV, argv);
            }
            ui.tile(icon, *color, r(a.x + 12.0, a.y + 12.0, 30.0, 30.0));
            ui.label_fit(name, a.x + 52.0, a.y + 32.0, T_BODY - 0.5, Regular, t.text, cw - 58.0);
        }
        y += TOOLS.len().div_ceil(cols) as f32 * 62.0 + 6.0;
        // Components
        y = group(ui, x, y, "Components");
        let vers: Vec<String> = snap.components.iter().filter(|c| c.kind == "box64").map(|c| c.version.clone()).collect();
        let refs: Vec<&str> = vers.iter().map(String::as_str).collect();
        let (c, h) = ui.row(x, y, w, "runtime", "Box64 version", "Another version can help when a program crashes", 150.0);
        if let Some(i) = ui.dropdown("box64", c, &refs, at(&vers, &snap.state.settings.box64)) {
            self.svc.update(|s| s.settings.box64 = vers[i].clone());
        }
        y += h;
        let own: Vec<String> = snap.components.iter().filter(|c| !c.bundled).map(|c| format!("{} {}", c.kind, c.version)).collect();
        let sub = if own.is_empty() { "Import a .tzst component file, for example a newer Box64".to_string() } else { format!("Imported: {}", own.join(", ")) };
        let (c, h) = ui.row(x, y, w, "download", "Add a component", &sub, 110.0);
        if ui.button(c, "", "Import", Kind::Secondary) {
            self.cmds.push(HostCmd::PickFile(Pick::Component));
        }
        y + h
    }

    // ---- Files -----------------------------------------------------------
    pub(crate) fn files(&mut self, ui: &mut Ui, x: f32, mut y: f32, w: f32) -> f32 {
        let t = ui.th;
        y = head(ui, x, y, w, "Files");
        let st = self.snap.storage;
        let used = st.runtime + st.envs + st.shared + st.backups;
        // On a low display the bar lies between the two numbers.
        let flat = ui.compact && w > 480.0;
        let up = if flat { 30.0 } else { 0.0 };
        ui.card(r(x, y, w, 96.0 - up));
        let text = format!("{} used by WinOS", size_text(used));
        ui.label(&text, x + 18.0, y + 28.0, T_BODY, Semibold, t.text);
        let free = format!("{} free", size_text(st.free));
        let fw = ui.width(&free, T_SMALL, Regular);
        ui.label(&free, x + w - 18.0 - fw, y + 28.0, T_SMALL, Regular, t.text2);
        let tw = ui.width(&text, T_BODY, Semibold);
        let bar = if flat { r(x + 34.0 + tw, y + 19.0, w - 68.0 - tw - fw, 8.0) } else { r(x + 18.0, y + 40.0, w - 36.0, 8.0) };
        ui.fill(bar, 4.0, t.hover);
        let mut bx = bar.x;
        let parts = [("System", st.runtime, t.accent), ("Environments", st.envs, TILES[3][0]), ("Drive D:", st.shared, TILES[4][0]), ("Backups", st.backups, TILES[1][0])];
        let mut lx = x + 18.0;
        for (n, v, c) in parts {
            let pw = bar.w * v as f32 / used.max(1) as f32;
            ui.fill(r(bx, bar.y, pw, 8.0), 0.0, c);
            bx += pw;
            let text = format!("{n} {}", size_text(v));
            let tw = ui.width(&text, T_SMALL - 0.5, Regular);
            if lx + tw + 14.0 < x + w - 10.0 {
                ui.fill(r(lx, y + 65.0 - up, 8.0, 8.0), 4.0, c);
                ui.label(&text, lx + 13.0, y + 73.0 - up, T_SMALL - 0.5, Regular, t.text2);
                lx += tw + 28.0;
            }
        }
        y += 108.0 - up;
        let tabs = ["Drive D:", "Drive C:", "Phone", "Backups"];
        if let Some(i) = ui.tabs("files", x, y, w, &tabs, self.file_tab) {
            self.file_tab = i;
            self.dir = self.file_root();
        }
        y += 52.0;
        let root = self.file_root();
        if !self.dir.starts_with(&root) {
            self.dir = root.clone();
        }
        if self.file_tab == 2 && self.phone.is_none() {
            let (c, h) = ui.row(
                x,
                y,
                w,
                "folder",
                "Phone storage is not connected",
                "Allow access to browse Downloads and use the phone's files as drive E:. You can also import single files without this.",
                100.0,
            );
            if ui.button(c, "", "Allow", Kind::Primary) {
                self.cmds.push(HostCmd::StorageAccess);
            }
            return y + h;
        }
        let rel = self.dir.strip_prefix(&root).unwrap_or(Path::new("")).to_string_lossy().into_owned();
        if !rel.is_empty() {
            if ui.icon_button(r(x - 6.0, y, 40.0, 40.0), "back", false, t.text) {
                self.dir = self.dir.parent().unwrap_or(&root).to_path_buf();
            }
            ui.label_fit(&rel.replace('/', " › "), x + 40.0, y + 26.0, T_BODY, Semibold, t.text, w - 50.0);
            y += 46.0;
        } else if self.file_tab == 0 {
            // Beside the tabs where there is room.
            let b = if w > 580.0 { r(x + w - 140.0, y - 51.0, 140.0, 38.0) } else { r(x, y, 140.0, 38.0) };
            if ui.button(b, "download", "Import file", Kind::Secondary) {
                self.cmds.push(HostCmd::PickFile(Pick::Program));
            }
            y += if w > 580.0 { 0.0 } else { 50.0 };
        }
        let mut list: Vec<(bool, String, u64, PathBuf)> = std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let m = std::fs::metadata(e.path()).ok()?;
                Some((!m.is_dir(), e.file_name().to_string_lossy().into_owned(), m.len(), e.path()))
            })
            .collect();
        list.sort_by_key(|f| (f.0, f.1.to_lowercase()));
        if list.is_empty() {
            ui.icon(if self.file_tab == 3 { "archive" } else { "folder" }, false, x + w / 2.0 - 17.0, y + 20.0, 34.0, t.text2);
            ui.label_center(if self.file_tab == 3 { "No backups yet" } else { "This folder is empty" }, r(x, y + 62.0, w, 24.0), T_BODY, Regular, t.text2);
            return y + 100.0;
        }
        let n = list.len().min(500);
        ui.card(r(x, y, w, n as f32 * 50.0));
        for (i, (is_file, name, size, path)) in list.into_iter().take(500).enumerate() {
            let c = r(x, y, w, 50.0);
            y += 50.0;
            if !ui.visible(c) {
                continue;
            }
            let program = is_file && program_file(&path);
            let more = match self.file_tab {
                0 | 3 => ui.menu_button(&format!("f-{name}"), r(c.right() - 44.0, c.y + 5.0, 40.0, 40.0), "more", &[("Save to phone".into(), false), ("Delete".into(), false)]),
                _ => None,
            };
            let hit = ui.tap(c);
            if i > 0 {
                ui.fill(r(x + 46.0, c.y, w - 46.0, 1.0), 0.0, t.border);
            }
            if ui.held(c) {
                ui.fill(c.inset(2.0), R_CTRL, t.hover);
            }
            ui.icon(
                if !is_file {
                    "folder"
                } else if program {
                    "window"
                } else {
                    "doc"
                },
                !is_file || program,
                x + 12.0,
                c.y + 14.0,
                I_M,
                if !is_file {
                    TILES[7][0]
                } else if program {
                    t.accent
                } else {
                    t.text2
                },
            );
            let s = if is_file { size_text(size) } else { String::new() };
            let sw = ui.width(&s, T_SMALL, Regular);
            ui.label(&s, c.right() - 54.0 - sw, c.y + 30.0, T_SMALL, Regular, t.text2);
            ui.label_fit(&name, x + 46.0, c.y + 30.0, T_BODY, Regular, t.text, w - 116.0 - sw);
            match more {
                Some(0) if is_file => self.cmds.push(HostCmd::SaveFile(path.clone())),
                Some(0) => ui.toast("Only single files can be saved", false),
                Some(_) => {
                    self.dialog = Some(Dialog::Confirm {
                        title: format!("Delete {name}?"),
                        body: "This cannot be undone. Apps that start from this file will stop working.".into(),
                        yes: "Delete".into(),
                        act: Act::DeleteFile(path.clone()),
                    })
                }
                None if hit && !is_file => {
                    self.dir = path;
                    ui.scroll_top(&scroll_key(&Page::Files));
                }
                None if hit && program => {
                    let env = self.add_env.clone();
                    let r = if self.file_tab == 2 {
                        std::fs::File::open(&path)
                            .map_err(|e| winos_runtime::core::Error::Io("Could not open the file".into(), e))
                            .and_then(|f| self.svc.import_file(f, &name, &env))
                    } else {
                        self.svc.add_existing(path, &env)
                    };
                    self.check(ui, r);
                }
                _ => {}
            }
        }
        y
    }
    fn file_root(&self) -> PathBuf {
        let p = &self.svc.paths;
        match self.file_tab {
            1 => p.prefix(&self.add_env).join("drive_c"),
            2 => self.phone.clone().unwrap_or_else(|| p.shared()),
            3 => p.backups(),
            _ => p.shared(),
        }
    }

    // ---- Settings --------------------------------------------------------
    pub(crate) fn settings(&mut self, ui: &mut Ui, x: f32, mut y: f32, w: f32) -> f32 {
        if self.split_settings() {
            // Two columns: categories on the left, the chosen one on the right.
            let lw = 268.0;
            head(ui, x, y, w, "Settings");
            let mut ly = y + 46.0;
            for i in ORDER {
                let (icon, color, name, _) = &CATEGORIES[i];
                let a = r(x, ly, lw, 44.0);
                if ui.tap(a) {
                    self.section = i;
                }
                if i == self.section || ui.held(a) {
                    ui.fill(a, R_CTRL, ui.th.text.a(if ui.th.dark { 24 } else { 14 }));
                }
                let v = ui.ease(&format!("section-{i}"), (i == self.section) as u8 as f32);
                ui.fill(r(a.x, a.y + 22.0 - 9.0 * v, 3.0, 18.0 * v), 1.5, ui.th.accent);
                ui.tile(icon, *color, r(a.x + 14.0, a.y + 9.0, 26.0, 26.0));
                ui.label_fit(name, a.x + 52.0, a.y + 27.0, T_BODY, if i == self.section { Semibold } else { Regular }, ui.th.text, lw - 60.0);
                ly += 44.0 + GAP_ROW;
            }
            let end = self.settings_section(ui, x + lw + 24.0, y, w - lw - 24.0);
            return ly.max(end);
        }
        if self.settings_open {
            if ui.button(r(x - 12.0, y - if ui.compact { 2.0 } else { 8.0 }, 116.0, H_CTRL), "back", "Settings", Kind::Subtle) {
                self.settings_open = false;
            }
            if ui.compact {
                // One line for the way back and the name of the category.
                ui.label_fit(CATEGORIES[self.section].2, x + 112.0, y + 23.0, T_SUB, Semibold, ui.th.text, w - 116.0);
            }
            return self.settings_section(ui, x, y + 34.0, w);
        }
        y = head(ui, x, y, w, "Settings");
        let t = ui.th;
        // Two columns where the display is wide but not high enough for the list beside its category.
        let cols = if w >= 560.0 { 2 } else { 1 };
        let (left, cw) = (x, (w - GAP_ROW * 2.0 * (cols - 1) as f32) / cols as f32);
        for (n, i) in ORDER.into_iter().enumerate() {
            let (icon, color, name, sub) = &CATEGORIES[i];
            let (x, w) = (left + (n % cols) as f32 * (cw + GAP_ROW * 2.0), cw);
            let a = r(x, y, w, 60.0);
            if ui.tap_card(a) {
                (self.section, self.settings_open) = (i, true);
                ui.scroll_top(&scroll_key(&Page::Settings));
            }
            ui.tile(icon, *color, r(x + 14.0, y + 13.0, 34.0, 34.0));
            ui.label_fit(name, x + 62.0, y + 27.0, T_BODY, Semibold, t.text, w - 104.0);
            ui.label_fit(sub, x + 62.0, y + 45.0, T_SMALL, Regular, t.text2, w - 104.0);
            ui.icon("right", false, a.right() - 30.0, y + 22.0, 16.0, t.text2);
            if n % cols == cols - 1 || n + 1 == ORDER.len() {
                y += 60.0 + if cols > 1 { GAP_ROW * 2.0 } else { GAP_ROW };
            }
        }
        y
    }
    /// Whether the window has room for the list and a category side by side. On a phone on its side it has not.
    pub(crate) fn split_settings(&self) -> bool {
        self.view.0 >= 740.0 && self.view.1 >= 400.0
    }
    fn settings_section(&mut self, ui: &mut Ui, x: f32, mut y: f32, w: f32) -> f32 {
        let t = ui.th;
        y = head(ui, x, y, w, CATEGORIES[self.section].2);
        let old = self.snap.state.settings.clone();
        let mut s = old.clone();
        y = match self.section {
            0 => {
                let (c, h) = ui.row(x, y, w, if t.dark { "moon" } else { "sun" }, "Theme", "", 180.0);
                if let Some(i) = ui.dropdown("theme", c, &labels(Theme::ALL, Theme::label), at(Theme::ALL, &s.theme)) {
                    s.theme = Theme::ALL[i];
                }
                y += h;
                y += ui.toggle_row(x, y, w, "list", "Show applications as a list", "", &mut s.list_view);
                let mut modern = s.modern_windows;
                let sub = "Light title bars and wider window buttons in Windows apps. Turn off to get the original look back";
                y += ui.toggle_row(x, y, w, "window", "Modern Window Appearance", sub, &mut modern);
                if modern != s.modern_windows {
                    let r = self.svc.set_modern_windows(modern);
                    if let Some(text) = self.check(ui, r) {
                        ui.toast(text, true);
                        s.modern_windows = modern;
                    }
                }
                y
            }
            1 => {
                let (c, h) = ui.row(x, y, w, "sort", "Sort applications by", "", 190.0);
                if let Some(i) = ui.dropdown("sortby", c, &labels(SortBy::ALL, SortBy::label), at(SortBy::ALL, &s.sort)) {
                    s.sort = SortBy::ALL[i];
                }
                y += h;
                y + ui.toggle_row(x, y, w, "sun", "Keep the screen on", "While a Windows app is open", &mut s.keep_awake)
            }
            2 => {
                let (c, h) = ui.row(x, y, w, "runtime", "Wine, Box64 and environments", "Versions, Windows tools, backups and components", 100.0);
                if ui.button(c, "", "Open", Kind::Secondary) {
                    self.go(Page::Runtime);
                }
                y + h
            }
            3 => self.graphics_rows(ui, x, y, w, &mut s.run),
            4 => self.audio_rows(ui, x, y, w, &mut s.run),
            5 => {
                let (c, h) = ui.row(x, y, w, "cursor", "Touch", "Trackpad moves the pointer like a laptop. Two fingers scroll, a two-finger tap is a right click", 210.0);
                if let Some(i) = ui.dropdown("ptr", c, &labels(PointerMode::ALL, PointerMode::label), at(PointerMode::ALL, &s.pointer)) {
                    s.pointer = PointerMode::ALL[i];
                }
                y += h;
                let (c, h) = ui.row(x, y, w, "speed", &format!("Pointer speed: {}%", s.pointer_speed), "", 200.0);
                if let Some(v) = ui.slider(c, s.pointer_speed, 25, 300, 25) {
                    s.pointer_speed = v;
                }
                y += h;
                y += ui.toggle_row(x, y, w, "pad", "Show on-screen controls", "Virtual controller for games. You can switch it while an app is open", &mut s.show_controls);
                let (_, h) = ui.row(x, y, w, "keyboard", "Physical devices", "Keyboards, mice and game controllers connected to the phone work without setup", 0.0);
                y + h
            }
            6 => {
                let (c, h) = ui.row(x, y, w, "storage", "Clear temporary files", "Removes logs and shader caches. Programs and saved data are kept", 100.0);
                if ui.button(c, "", "Clear", Kind::Secondary) {
                    let n = self.svc.clean_caches();
                    ui.toast(format!("Freed {}", size_text(n)), true);
                }
                y += h;
                let (c, h) = ui.row(x, y, w, "folder", "Files and backups", &format!("{} free on this phone", size_text(self.snap.storage.free)), 100.0);
                if ui.button(c, "", "Open", Kind::Secondary) {
                    self.go(Page::Files);
                }
                y + h
            }
            7 => self.speed_rows(ui, x, y, w, &mut s.run),
            8 => {
                y += ui.toggle_row(x, y, w, "doc", "Record a detailed log", "Slows apps down. Turn on only to find a problem", &mut s.logging);
                self.pair_rows(ui, x, y, w, &mut s.run, None)
            }
            DESKTOP => self.desktop_settings(ui, x, y, w, &mut s.desktop),
            _ => self.about(ui, x, y, w),
        };
        if s != old {
            self.svc.update(|st| st.settings = s);
            self.snap = self.svc.snapshot();
        }
        y
    }
    fn about(&mut self, ui: &mut Ui, x: f32, mut y: f32, w: f32) -> f32 {
        let t = ui.th;
        ui.card(r(x, y, w, 88.0));
        logo(ui, r(x + 18.0, y + 20.0, 48.0, 48.0));
        ui.label("WinOS", x + 84.0, y + 40.0, T_HEAD, Semibold, t.text);
        ui.label(&format!("Version {}", env!("CARGO_PKG_VERSION")), x + 84.0, y + 62.0, T_SMALL, Regular, t.text2);
        y += 100.0;
        let text = "WinOS is an independent app. It is not made or endorsed by Microsoft or by the Winlator project.\n\nIt runs Windows programs with these open-source components:\n\nWine 10.10 (LGPL 2.1) · Box64 (MIT) · GNU C Library (LGPL 2.1) · Mesa Turnip and llvmpipe (MIT) · Vortek Vulkan bridge (LGPL 2.1) · LLVM (Apache 2.0 with exceptions) · Wine Mono (LGPL, GPL, MIT, MS-PL, MPL) · DXVK (zlib) · VKD3D (LGPL 2.1) · GStreamer, GnuTLS, X.Org and other libraries · Liberation fonts (OFL 1.1) · Inter (OFL 1.1) · Fluent UI System Icons (MIT)\n\nThe builds of Wine, Box64 and the libraries come from the Winlator project (LGPL 2.1). WinOS builds the OpenGL library and the Vulkan bridge itself. License texts and source links are in docs/LICENSES.md of the WinOS source code.";
        let h = ui.para_height(text, w - 36.0, T_BODY) + 32.0;
        ui.card(r(x, y, w, h));
        ui.para(text, x + 18.0, y + 14.0, w - 36.0, T_BODY, t.text2);
        y + h
    }

    // ---- Diagnostics -----------------------------------------------------
    pub(crate) fn diagnostics(&mut self, ui: &mut Ui, x: f32, mut y: f32, w: f32) -> f32 {
        let t = ui.th;
        let d = self.snap.device.clone();
        y = head(ui, x, y, w, "Diagnostics");
        // Read again only when the state changes, not on every frame.
        if self.diag.as_ref().is_none_or(|c| c.rev != self.rev) {
            let miss = if self.snap.ready { self.svc.verify_runtime() } else { vec![] };
            let tail = log_tail(&self.svc.paths.logs().join("last-run.log"), 3000);
            self.diag = Some(DiagCache { rev: self.rev, miss, tail });
        }
        let cache = self.diag.as_ref().map(|c| (c.miss.clone(), c.tail.clone())).unwrap_or_default();
        let miss = cache.0;
        let check = self.snap.state.start_check.clone();
        let free = self.snap.storage.free;
        let arm = d.arch == "aarch64";
        let gpu = if d.gpu.is_empty() { "Unknown graphics chip".to_string() } else { d.gpu.clone() };
        // (status 0 ok, 1 limited, 2 problem)
        let checks = [
            (if arm { 0 } else { 2 }, "Processor", if arm { format!("64-bit ARM, {} cores", d.cores) } else { format!("{} is not supported on phones", d.arch) }),
            (
                match &check {
                    _ if !self.snap.ready || !miss.is_empty() => 2,
                    Some(c) => [2, 0][c.ok as usize],
                    None => 1,
                },
                "Windows support",
                if !self.snap.ready {
                    "Not set up yet".into()
                } else if miss.is_empty() {
                    match &check {
                        Some(c) => c.text.clone(),
                        None => "Files are complete. No program was started yet".into(),
                    }
                } else {
                    format!("Missing: {}", miss.join(", "))
                },
            ),
            (
                if d.graphics() == Graphics::Turnip { 0 } else { 1 },
                "3D graphics",
                match (d.graphics(), &d.vulkan) {
                    (Graphics::Turnip, _) => format!("{gpu}. DirectX 9 to 12 through Vulkan"),
                    (Graphics::Bridge, Some(v)) => {
                        format!("{}. DirectX 9 to 11 use this phone's Vulkan {}.{} driver. Experimental: check a program really draws correctly", v.name, v.api.0, v.api.1)
                    }
                    (_, v) => format!(
                        "{gpu}. OpenGL and DirectX 9 to 11 are drawn by the processor, which is slow. No DirectX 12 or Vulkan{}",
                        v.as_ref().and_then(|v| v.unusable()).map_or(String::new(), |why| format!(". {why}"))
                    ),
                },
            ),
            (
                if d.memory_mb >= 5500 { 0 } else { 1 },
                "Memory",
                format!("{:.1} GB{}", d.memory_mb as f64 / 1024.0, if d.memory_mb >= 5500 { "" } else { ". Large programs may close" }),
            ),
            (if free > 2_000_000_000 { 0 } else { 1 }, "Free storage", size_text(free)),
            (
                if d.page_size == 4096 { 0 } else { 2 },
                "Memory page size",
                if d.page_size == 4096 { "4 KB".into() } else { format!("{} KB. The included Wine needs 4 KB pages", d.page_size / 1024) },
            ),
        ];
        // Summary first, then every check in one card.
        let count = |n: usize| checks.iter().filter(|c| c.0 == n).count();
        let (bad, limited) = (count(2), count(1));
        let plural = |n: usize, s: &str| format!("{n} {s}{}", if n == 1 { "" } else { "s" });
        let (icon, c, text) = match (bad, limited) {
            (0, 0) => ("check", t.ok, "No problems found".to_string()),
            (0, l) => ("warning", t.warn, plural(l, "limit")),
            (b, 0) => ("error", t.bad, plural(b, "problem")),
            (b, l) => ("error", t.bad, format!("{} and {}", plural(b, "problem"), plural(l, "limit"))),
        };
        y += ui.info_bar(x, y, w, icon, c, &text) + 8.0;
        let heights: Vec<f32> = checks.iter().map(|c| ui.para_height(&c.2, w - 72.0, T_SMALL) + 40.0).collect();
        ui.card(r(x, y, w, heights.iter().sum()));
        for (i, ((s, k, v), h)) in checks.iter().zip(heights).enumerate() {
            let (icon, c) = [("check", t.ok), ("warning", t.warn), ("error", t.bad)][*s];
            if i > 0 {
                ui.fill(r(x + 54.0, y, w - 54.0, 1.0), 0.0, t.border);
            }
            ui.icon(icon, true, x + 17.0, y + h / 2.0 - 11.0, I_M, c);
            ui.label(k, x + 54.0, y + 24.0, T_BODY, Semibold, t.text);
            ui.para(v, x + 54.0, y + 29.0, w - 72.0, T_SMALL, t.text2);
            y += h;
        }
        y += 8.0;
        if !d.model.is_empty() {
            let (_, h) = ui.row(x, y, w, "info", &d.model, &format!("Android {}", d.android), 0.0);
            y += h;
        }
        let (label, icon) = if self.snap.ready { ("Test Windows support", "play") } else { ("Set up now", "download") };
        if arm || cfg!(not(target_os = "android")) {
            if ui.button(r(x, y + 4.0, w.min(250.0), 40.0), icon, label, Kind::Primary) {
                let r = if self.snap.ready { self.svc.test_start() } else { self.svc.install_runtime() };
                self.check(ui, r);
            }
            y += 48.0;
        }
        let bw = ui.button_width("share", "Share report");
        if ui.button(r(x, y + 4.0, bw, 40.0), "share", "Share report", Kind::Secondary) {
            self.cmds.push(HostCmd::ShareText(self.svc.report()));
        }
        if ui.button(r(x + bw + 10.0, y + 4.0, 104.0, 40.0), "copy", "Copy", Kind::Secondary) {
            self.cmds.push(HostCmd::CopyText(self.svc.report()));
            ui.toast("Report copied", true);
        }
        y += 60.0;
        if !self.snap.state.activity.is_empty() {
            y = group(ui, x, y, "Activity");
            y = self.activity(ui, x, y, w, 12) + 14.0;
        }
        let text = cache.1;
        if !text.is_empty() {
            y = group(ui, x, y, "Last log");
            let h = ui.para_height(&text, w - 32.0, 11.5) + 24.0;
            ui.card(r(x, y, w, h));
            ui.para(&text, x + 16.0, y + 12.0, w - 32.0, 11.5, t.text2);
            y += h;
        }
        y
    }
}
type App_ = winos_runtime::core::model::App;

fn program_file(p: &Path) -> bool {
    p.extension().is_some_and(|e| ["exe", "msi", "bat", "cmd", "zip"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// Diagnostics facts read from disk, kept until the app state changes.
pub(crate) struct DiagCache {
    pub rev: u64,
    pub miss: Vec<String>,
    pub tail: String,
}

/// The last `n` bytes of a log file, without reading the rest of it.
pub(crate) fn log_tail(path: &Path, n: u64) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(path) else { return String::new() };
    let len = f.metadata().map_or(0, |m| m.len());
    let mut buf = Vec::new();
    if f.seek(SeekFrom::Start(len.saturating_sub(n))).is_ok() && f.read_to_end(&mut buf).is_ok() {
        String::from_utf8_lossy(&buf).into_owned()
    } else {
        String::new()
    }
}
