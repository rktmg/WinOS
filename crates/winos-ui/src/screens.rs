//! The seven sections and the app details page. Each draws at `(x, y)` and returns its bottom edge.
use crate::app::{letter_icon, logo, Act, App, Dialog, HostCmd, Page, Pick};
use crate::canvas::*;
use crate::text::Weight::{Regular, Semibold};
use crate::ui::*;
use std::path::{Path, PathBuf};
use winos_runtime::core::model::*;
use winos_runtime::environment::{resolve_directx, windows_path};
use winos_runtime::install;
use winos_runtime::service::Draft;

fn size_text(b: u64) -> String {
    match b {
        0..1_000_000 => format!("{} KB", b.div_ceil(1000)),
        1_000_000..1_000_000_000 => format!("{:.0} MB", b as f64 / 1e6),
        _ => format!("{:.1} GB", b as f64 / 1e9),
    }
}
fn ago(t: u64) -> String {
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
fn labels<T: Copy>(all: &[T], f: impl Fn(T) -> &'static str) -> Vec<&'static str> {
    all.iter().map(|x| f(*x)).collect()
}
fn at<T: PartialEq>(all: &[T], v: &T) -> usize {
    all.iter().position(|x| x == v).unwrap_or(0)
}
fn head(ui: &mut Ui, x: f32, y: f32, w: f32, s: &str) -> f32 {
    ui.label_fit(s, x, y + 26.0, T_TITLE, Semibold, ui.th.text, w);
    y + 46.0
}
fn group(ui: &mut Ui, x: f32, y: f32, s: &str) -> f32 {
    ui.label(s, x, y + 18.0, T_BODY, Semibold, ui.th.text);
    y + 30.0
}

impl App {
    // ---- Home ------------------------------------------------------------
    pub(crate) fn home(&mut self, ui: &mut Ui, x: f32, mut y: f32, w: f32) -> f32 {
        let t = ui.th;
        let snap = self.snap.clone();
        logo(ui, r(x, y, 40.0, 40.0));
        ui.label("WinOS", x + 54.0, y + 19.0, 21.0, Semibold, t.text);
        ui.label_fit("Windows apps on your phone", x + 54.0, y + 38.0, T_SMALL + 0.5, Regular, t.text2, w - 60.0);
        y += 62.0;
        if !snap.ready {
            return self.setup_card(ui, x, y, w);
        }
        let mut apps: Vec<App_> = snap.state.apps.clone();
        apps.sort_by_key(|a| std::cmp::Reverse((a.last_run, a.added)));
        if apps.is_empty() {
            let a = r(x, y, w, 188.0);
            ui.card(a);
            ui.icon("add", false, x + w / 2.0 - 18.0, y + 24.0, 36.0, t.accent);
            ui.label_center("Add your first Windows app", r(x + 12.0, y + 68.0, w - 24.0, 24.0), T_HEAD, Semibold, t.text);
            ui.label_center("Pick an EXE, MSI or ZIP file from your phone", r(x + 12.0, y + 92.0, w - 24.0, 22.0), T_BODY, Regular, t.text2);
            if ui.button(r(x + w / 2.0 - 84.0, y + 128.0, 168.0, 40.0), "folder", "Choose file", Kind::Primary) {
                self.cmds.push(HostCmd::PickFile(Pick::Program));
            }
            y += 204.0;
        } else {
            y = group(ui, x, y, "Continue");
            // The most recent app gets the prominent spot, the rest a compact grid.
            let a = apps[0].clone();
            let c = r(x, y, w, 92.0);
            let play = ui.tap(r(c.right() - 116.0, y + 26.0, 100.0, 40.0));
            if ui.tap_card(c) {
                self.go(Page::App(a.id.clone()));
            }
            self.app_icon(ui, &a.id, &a.name, r(x + 16.0, y + 16.0, 60.0, 60.0));
            ui.label_fit(&a.name, x + 92.0, y + 42.0, T_HEAD, Semibold, t.text, w - 216.0);
            ui.label_fit(&ago(a.last_run), x + 92.0, y + 63.0, T_SMALL, Regular, t.text2, w - 216.0);
            ui.button(r(c.right() - 116.0, y + 26.0, 100.0, 40.0), "play", "Open", Kind::Primary);
            if play {
                self.launch(ui, &a.id);
            }
            y += 104.0;
            let mut rest: Vec<App_> = apps.iter().skip(1).filter(|a| a.favorite).cloned().collect();
            rest.extend(apps.iter().skip(1).filter(|a| !a.favorite).cloned());
            rest.truncate(if w > 600.0 { 6 } else { 4 });
            if !rest.is_empty() {
                y = self.tiles(ui, x, y, w, &rest, true);
            }
            if ui.button(r(x, y, 170.0, 40.0), "add", "Add application", Kind::Secondary) {
                self.go(Page::Add);
            }
            if ui.button(r(x + 182.0, y, 130.0, 40.0), "", "All apps", Kind::Subtle) {
                self.go(Page::Apps);
            }
            y += 56.0;
        }
        // Status: runtime, graphics, storage.
        let cols = if w > 640.0 { 3 } else { 1 };
        let cw = (w - GAP * (cols - 1) as f32) / cols as f32;
        let missing = self.svc_missing();
        let st = snap.storage;
        let turnip = snap.device.turnip();
        let check = self.snap.state.start_check.clone();
        let cards = [
            (
                "runtime",
                "Windows support",
                match &check {
                    _ if missing > 0 => format!("{missing} files missing"),
                    Some(c) if c.ok => "Ready".to_string(),
                    Some(_) => "Installed, but programs do not start".into(),
                    None => "Installed, not tested yet".into(),
                },
                match &check {
                    _ if missing > 0 => t.bad,
                    Some(c) => [t.bad, t.ok][c.ok as usize],
                    None => t.warn,
                },
                Page::Runtime,
            ),
            ("speed", "3D graphics", if turnip { "Vulkan available".into() } else { "Not available on this device".into() }, if turnip { t.ok } else { t.warn }, Page::Diagnostics),
            (
                "storage",
                "Storage",
                format!("{} used, {} free", size_text(st.runtime + st.envs + st.shared + st.backups), size_text(st.free)),
                if st.free > 2_000_000_000 { t.ok } else { t.warn },
                Page::Files,
            ),
        ];
        for (i, (icon, name, text, c, page)) in cards.into_iter().enumerate() {
            let a = r(x + (i % cols) as f32 * (cw + GAP), y + (i / cols) as f32 * 76.0, cw, 64.0);
            if ui.tap_card(a) {
                self.go(page);
            }
            ui.icon(icon, false, a.x + 16.0, a.y + 21.0, 22.0, t.accent);
            ui.label_fit(name, a.x + 52.0, a.y + 27.0, T_BODY, Semibold, t.text, cw - 64.0);
            ui.fill(r(a.x + 52.0, a.y + 40.0, 8.0, 8.0), 4.0, c);
            ui.label_fit(&text, a.x + 66.0, a.y + 48.0, T_SMALL, Regular, t.text2, cw - 78.0);
        }
        y += (3usize.div_ceil(cols)) as f32 * 76.0 + 8.0;
        if !snap.state.activity.is_empty() {
            y = group(ui, x, y, "Recent activity");
            y = self.activity(ui, x, y, w, 4);
        }
        y
    }
    fn svc_missing(&self) -> usize {
        self.svc.verify_runtime().len()
    }
    fn activity(&mut self, ui: &mut Ui, x: f32, y: f32, w: f32, n: usize) -> f32 {
        let l: Vec<_> = self.snap.state.activity.iter().take(n).cloned().collect();
        let h = l.len() as f32 * 40.0 + 8.0;
        ui.card(r(x, y, w, h));
        let t = ui.th;
        for (i, a) in l.iter().enumerate() {
            let ly = y + 4.0 + i as f32 * 40.0;
            ui.icon(if a.ok { "check" } else { "error" }, false, x + 16.0, ly + 11.0, 18.0, if a.ok { t.ok } else { t.bad });
            let when = ago(a.time);
            let ww = ui.width(&when, T_SMALL, Regular);
            ui.label(&when, x + w - 16.0 - ww, ly + 25.0, T_SMALL, Regular, t.text2);
            ui.label_fit(&a.text, x + 46.0, ly + 25.0, T_BODY - 0.5, Regular, t.text, w - 78.0 - ww);
        }
        y + h
    }
    fn setup_card(&mut self, ui: &mut Ui, x: f32, y: f32, w: f32) -> f32 {
        let t = ui.th;
        let text = "WinOS needs to unpack Wine, Box64 and the system libraries once. They are included in the app, so no download is needed. This uses about 750 MB.";
        let arm = self.snap.device.arch == "aarch64" || cfg!(not(target_os = "android"));
        let th = ui.para_height(text, w - 48.0, T_BODY);
        let h = th + if arm { 168.0 } else { 200.0 };
        ui.card(r(x, y, w, h));
        ui.icon("box", false, x + 24.0, y + 24.0, 30.0, t.accent);
        ui.label("Set up Windows support", x + 24.0, y + 82.0, 19.0, Semibold, t.text);
        let py = y + 94.0;
        ui.para(text, x + 24.0, py, w - 48.0, T_BODY, t.text2);
        if !arm {
            ui.para("This device is not 64-bit ARM, so Windows apps cannot run on it.", x + 24.0, py + th + 6.0, w - 48.0, T_BODY, t.bad);
        }
        if ui.button_on(r(x + 24.0, y + h - 60.0, 150.0, 42.0), "download", "Set up now", Kind::Primary, arm) {
            let r = self.svc.install_runtime();
            self.check(ui, r);
        }
        y + h
    }

    // ---- Applications ----------------------------------------------------
    /// Grid of app tiles.
    fn tiles(&mut self, ui: &mut Ui, x: f32, y: f32, w: f32, apps: &[App_], small: bool) -> f32 {
        let t = ui.th;
        let cols = ((w + GAP) / if small { 168.0 } else { 164.0 }).floor().max(2.0);
        let cw = (w - GAP * (cols - 1.0)) / cols;
        let ch = if small { 66.0 } else { 176.0 };
        for (i, a) in apps.iter().enumerate() {
            let c = r(x + (i as f32 % cols) * (cw + GAP), y + (i as f32 / cols).floor() * (ch + GAP), cw, ch);
            if !ui.visible(c) {
                continue;
            }
            if small {
                if ui.tap_card(c) {
                    self.launch(ui, &a.id);
                }
                self.app_icon(ui, &a.id, &a.name, r(c.x + 12.0, c.y + 13.0, 40.0, 40.0));
                ui.label_fit(&a.name, c.x + 62.0, c.y + 38.0, T_BODY, Regular, t.text, cw - 72.0);
                continue;
            }
            let star = r(c.right() - 38.0, c.y + 4.0, 34.0, 34.0);
            let fav = ui.tap(star);
            let play = r(c.x + 12.0, c.bottom() - 46.0, cw - 24.0, 34.0);
            let go = ui.tap(play);
            if ui.tap_card(c) {
                self.go(Page::App(a.id.clone()));
            }
            self.app_icon(ui, &a.id, &a.name, r(c.x + 14.0, c.y + 14.0, 48.0, 48.0));
            ui.icon("star", a.favorite, star.x + 7.0, star.y + 7.0, 20.0, if a.favorite { t.warn } else { t.text2 });
            ui.label_fit(&a.name, c.x + 14.0, c.y + 86.0, T_BODY, Semibold, t.text, cw - 28.0);
            let (sub, col) = self.app_status(a, t.bad);
            ui.label_fit(&sub, c.x + 14.0, c.y + 106.0, T_SMALL, Regular, col.unwrap_or(t.text2), cw - 28.0);
            ui.button(play, "play", if a.kind == AppKind::Installer { "Install" } else { "Open" }, Kind::Secondary);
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
    fn app_status(&self, a: &App_, bad: Color) -> (String, Option<Color>) {
        if a.last_error.is_some() {
            ("Last start failed".into(), Some(bad))
        } else {
            (format!("{} · {}", if a.arch.is_empty() { a.kind.label() } else { &a.arch }, ago(a.last_run)), None)
        }
    }
    pub(crate) fn apps(&mut self, ui: &mut Ui, x: f32, mut y: f32, w: f32) -> f32 {
        let t = ui.th;
        let set = self.snap.state.settings.clone();
        let list = set.list_view;
        if ui.icon_button(r(x + w - 40.0, y - 4.0, 40.0, 40.0), if list { "grid" } else { "list" }, false, t.text) {
            self.svc.update(|s| s.settings.list_view = !list);
        }
        let sorts: Vec<(String, bool)> = SortBy::ALL.iter().map(|s| (s.label().to_string(), *s == set.sort)).collect();
        if let Some(i) = ui.menu_button("sort", r(x + w - 84.0, y - 4.0, 40.0, 40.0), "sort", &sorts) {
            self.svc.update(|s| s.settings.sort = SortBy::ALL[i]);
        }
        y = head(ui, x, y, w - 96.0, "Applications");
        let mut q = std::mem::take(&mut self.search);
        ui.text_field("search", r(x, y, w, 42.0), &mut q, "Search apps");
        ui.icon("search", false, x + w - 32.0, y + 11.0, 20.0, t.text2);
        self.search = q;
        y += 50.0;
        let names = ["All", "Favorites", "Programs", "Installers"];
        if let Some(i) = ui.tabs(x, y, w, &names, self.filter) {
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
            ui.label_center(msg, r(x, y + 40.0, w, 24.0), T_HEAD, Semibold, t.text2);
            if empty && ui.button(r(x + w / 2.0 - 92.0, y + 82.0, 184.0, 42.0), "add", "Add application", Kind::Primary) {
                self.go(Page::Add);
            }
            return y + 150.0;
        }
        if !list {
            return self.tiles(ui, x, y, w, &l, false);
        }
        for a in &l {
            let c = r(x, y, w, 64.0);
            let b = r(c.right() - 104.0, y + 13.0, 92.0, 38.0);
            let go = ui.tap(b);
            if ui.tap_card(c) {
                self.go(Page::App(a.id.clone()));
            }
            if ui.visible(c) {
                self.app_icon(ui, &a.id, &a.name, r(x + 14.0, y + 12.0, 40.0, 40.0));
                ui.label_fit(&a.name, x + 68.0, y + 29.0, T_BODY, Semibold, t.text, w - 190.0);
                let (s, col) = self.app_status(a, t.bad);
                ui.label_fit(&s, x + 68.0, y + 48.0, T_SMALL, Regular, col.unwrap_or(t.text2), w - 190.0);
                ui.button(b, "play", "Open", Kind::Secondary);
            }
            if go {
                self.launch(ui, &a.id);
            }
            y += 72.0;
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
        if ui.button(r(x - 12.0, y - 6.0, 96.0, 38.0), "back", "Back", Kind::Subtle) {
            self.page = Page::Apps;
        }
        y += 42.0;
        self.app_icon(ui, id, &a.name, r(x, y, 72.0, 72.0));
        if ui.tap(r(x, y, 72.0, 72.0)) {
            self.cmds.push(HostCmd::PickFile(Pick::Icon(id.into())));
        }
        ui.label_fit(&a.name, x + 90.0, y + 30.0, 22.0, Semibold, t.text, w - 90.0);
        let by = if a.publisher.is_empty() { a.kind.label().to_string() } else { a.publisher.clone() };
        ui.label_fit(&format!("{by} · {}", ago(a.last_run)), x + 90.0, y + 54.0, T_SMALL + 0.5, Regular, t.text2, w - 90.0);
        y += 90.0;
        let exists = self.svc.app_exists(&a);
        if ui.button_on(r(x, y, 130.0, 44.0), "play", if a.kind == AppKind::Installer { "Install" } else { "Open" }, Kind::Primary, exists) {
            self.launch(ui, id);
        }
        if ui.icon_button(r(x + 142.0, y + 2.0, 40.0, 40.0), "star", a.favorite, if a.favorite { t.warn } else { t.text }) {
            self.edit(id, |a| a.favorite = !a.favorite);
        }
        let items: Vec<(String, bool)> = ["Add to home screen", "Change icon", "Remove from library"].iter().map(|s| (s.to_string(), false)).collect();
        match ui.menu_button("app-more", r(x + 186.0, y + 2.0, 40.0, 40.0), "more", &items) {
            Some(0) => self.cmds.push(HostCmd::Shortcut { id: id.into(), name: a.name.clone() }),
            Some(1) => self.cmds.push(HostCmd::PickFile(Pick::Icon(id.into()))),
            Some(2) => {
                self.dialog = Some(Dialog::Confirm {
                    title: format!("Remove {}?", a.name),
                    body:
                        "The app leaves your library. Its files and saved data stay in the environment. To uninstall it completely, open Runtime and use Uninstall programs first."
                            .into(),
                    yes: "Remove".into(),
                    act: Act::RemoveApp(id.into()),
                })
            }
            _ => {}
        }
        y += 60.0;
        let note = if !exists { Some("The program file is missing. It may have been moved, deleted or uninstalled.".to_string()) } else { a.last_error.clone() };
        if let Some(n) = note {
            let h = ui.para_height(&n, w - 64.0, T_BODY) + 24.0;
            ui.fill(r(x, y, w, h), RADIUS, t.bad.a(28));
            ui.icon("warning", false, x + 16.0, y + 12.0, 20.0, t.bad);
            ui.para(&n, x + 48.0, y + 11.0, w - 64.0, T_BODY, t.text);
            y += h + 14.0;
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
    fn graphics_rows(&mut self, ui: &mut Ui, x: f32, mut y: f32, w: f32, c: &mut RunConfig) -> f32 {
        let names: Vec<String> = RESOLUTIONS.iter().map(|r| format!("{} × {}", r.0, r.1)).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let (a, h) = ui.row(x, y, w, "window", "Screen size", "Smaller sizes run faster. The picture is scaled to fill the screen", 190.0);
        if let Some(i) = ui.dropdown("res", a, &refs, at(RESOLUTIONS, &(c.width, c.height))) {
            (c.width, c.height) = RESOLUTIONS[i];
        }
        y += h;
        let turnip = self.snap.device.turnip();
        let sub = if turnip {
            format!("Automatic uses {}", resolve_directx(DirectX::Auto, true).label())
        } else {
            "This device has no supported Vulkan driver, so 3D is off for every option".into()
        };
        let (a, h) = ui.row(x, y, w, "speed", "Direct3D", &sub, 250.0);
        if let Some(i) = ui.dropdown("dx", a, &labels(DirectX::ALL, DirectX::label), at(DirectX::ALL, &c.directx)) {
            c.directx = DirectX::ALL[i];
        }
        y + h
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
                let a = r(x + 20.0, y, w - 20.0, 44.0);
                ui.card(a);
                let del = ui.icon_button(r(a.right() - 42.0, y + 3.0, 38.0, 38.0), "delete", false, t.text2);
                if ui.tap(a) {
                    self.dialog = Some(Dialog::Pair { dll, app: app.map(str::to_string), name: k.clone(), value: v.clone() });
                }
                ui.label_fit(&format!("{k} = {v}"), a.x + 16.0, y + 27.0, T_BODY, Regular, t.text, a.w - 70.0);
                if del {
                    map.remove(&k);
                }
                y += 50.0;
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
        let a = r(x, y, w, 196.0);
        ui.card(a);
        ui.icon("download", false, x + w / 2.0 - 20.0, y + 26.0, 40.0, t.accent);
        ui.label_center("Choose a Windows program", r(x + 12.0, y + 76.0, w - 24.0, 24.0), T_HEAD, Semibold, t.text);
        ui.label_center("EXE, MSI, BAT, or a ZIP with a portable program", r(x + 12.0, y + 100.0, w - 24.0, 22.0), T_BODY, Regular, t.text2);
        if ui.button(r(x + w / 2.0 - 84.0, y + 136.0, 168.0, 42.0), "folder", "Browse files", Kind::Primary) {
            self.cmds.push(HostCmd::PickFile(Pick::Program));
        }
        y += 212.0;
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
                ui.icon("window", false, x + 16.0, y + 15.0, 22.0, t.accent);
                ui.label_fit(&f.file_name().unwrap_or_default().to_string_lossy(), x + 52.0, y + 31.0, T_BODY, Regular, t.text, w - 90.0);
                ui.icon("add", false, c.right() - 36.0, y + 16.0, 20.0, t.text2);
                y += 58.0;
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
            let h = ui.para_height(&n, w - 64.0, T_BODY) + 24.0;
            ui.fill(r(x, *y, w, h), RADIUS, t.warn.a(34));
            ui.icon("warning", false, x + 16.0, *y + 12.0, 20.0, t.warn);
            ui.para(&n, x + 48.0, *y + 11.0, w - 64.0, T_BODY, t.text);
            *y += h + 12.0;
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
        let mw = ui.button_width("play", main);
        let ok = !d.name.trim().is_empty();
        let start = ui.button_on(r(x, *y, mw, 44.0), "play", main, Kind::Primary, ok);
        let add = ui.button_on(r(x + mw + 10.0, *y, 104.0, 44.0), "", "Add only", Kind::Secondary, ok);
        let cancel = ui.button(r(x + mw + 122.0, *y, 84.0, 44.0), "", "Cancel", Kind::Subtle);
        *y += 60.0;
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
        let dx = resolve_directx(snap.state.settings.run.directx, snap.device.turnip());
        let facts = [
            ("window", "Wine", install::WINE_VERSION.to_string()),
            ("runtime", "Box64", snap.state.settings.box64.clone()),
            ("speed", "Direct3D", dx.label().to_string()),
            ("puzzle", "Vulkan", if snap.device.turnip() { format!("Turnip {}", install::TURNIP_VERSION) } else { "No supported driver".into() }),
            ("speaker", "Sound", if snap.state.settings.run.audio { "On".into() } else { "Off".into() }),
            ("box", "Processor", format!("{} ({} cores)", if snap.device.arch == "aarch64" { "ARM64" } else { snap.device.arch }, snap.device.cores)),
        ];
        let cols = if w > 700.0 { 3 } else { 2 };
        let cw = (w - GAP * (cols - 1) as f32) / cols as f32;
        for (i, (icon, k, v)) in facts.iter().enumerate() {
            let a = r(x + (i % cols) as f32 * (cw + GAP), y + (i / cols) as f32 * 82.0, cw, 70.0);
            ui.card(a);
            ui.icon(icon, false, a.x + 14.0, a.y + 14.0, 18.0, t.accent);
            ui.label(k, a.x + 40.0, a.y + 28.0, T_SMALL, Regular, t.text2);
            ui.label_fit(v, a.x + 14.0, a.y + 54.0, T_BODY, Semibold, t.text, cw - 24.0);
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
        if ui.button(r(x + w - 90.0, y - 6.0, 90.0, 36.0), "plus", "New", Kind::Subtle) {
            self.dialog = Some(Dialog::NewEnv(String::new()));
        }
        y = group(ui, x, y, "Environments");
        for e in &snap.state.envs {
            let n = snap.state.apps.iter().filter(|a| a.env_id == e.id).count();
            let c = r(x, y, w, 64.0);
            ui.card(c);
            ui.icon("box", false, x + 18.0, y + 21.0, 22.0, t.accent);
            ui.label_fit(&e.name, x + 56.0, y + 29.0, T_BODY, Semibold, t.text, w - 290.0);
            ui.label_fit(&format!("{n} app{}", if n == 1 { "" } else { "s" }), x + 56.0, y + 48.0, T_SMALL, Regular, t.text2, w - 290.0);
            let key = format!("win-{}", e.id);
            if let Some(i) =
                ui.dropdown(&key, r(c.right() - 208.0, y + 14.0, 148.0, 36.0), &labels(WindowsVersion::ALL, WindowsVersion::label), at(WindowsVersion::ALL, &e.windows))
            {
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
                Some(2) => self.dialog = Some(Dialog::Confirm { title: format!("Reset {}?", e.name), body: warn.into(), yes: "Reset".into(), act: Act::ResetEnv(e.id.clone()) }),
                Some(3) => self.dialog = Some(Dialog::Confirm { title: format!("Delete {}?", e.name), body: warn.into(), yes: "Delete".into(), act: Act::DeleteEnv(e.id.clone()) }),
                _ => {}
            }
            y += 72.0;
        }
        let (c, h) = ui.row(x, y, w, "archive", "Restore a backup", "Adds the backup as a new environment", 110.0);
        if ui.button(c, "", "Choose", Kind::Secondary) {
            self.cmds.push(HostCmd::PickFile(Pick::Backup));
        }
        y += h + 8.0;
        // Tools
        y = group(ui, x, y, "Windows tools");
        const TOOLS: [(&str, &str, &[&str]); 7] = [
            ("wrench", "Uninstall programs", &["uninstaller"]),
            ("settings", "Wine settings", &["winecfg"]),
            ("list", "Registry editor", &["regedit"]),
            ("folder", "File explorer", &["winefile"]),
            ("pulse", "Task manager", &["taskmgr"]),
            ("doc", "Notepad", &["notepad"]),
            ("window", "Command prompt", &["wineconsole", "cmd"]),
        ];
        let cols = if w > 700.0 { 3 } else { 2 };
        let cw = (w - GAP * (cols - 1) as f32) / cols as f32;
        for (i, (icon, name, argv)) in TOOLS.iter().enumerate() {
            let a = r(x + (i % cols) as f32 * (cw + GAP), y + (i / cols) as f32 * 62.0, cw, 52.0);
            if ui.tap_card(a) {
                self.tool(ui, name, DEFAULT_ENV, argv);
            }
            ui.icon(icon, false, a.x + 14.0, a.y + 15.0, 22.0, t.accent);
            ui.label_fit(name, a.x + 46.0, a.y + 31.0, T_BODY, Regular, t.text, cw - 54.0);
        }
        y += TOOLS.len().div_ceil(cols) as f32 * 62.0 + 8.0;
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
        ui.card(r(x, y, w, 92.0));
        ui.label(&format!("{} used by WinOS", size_text(used)), x + 18.0, y + 28.0, T_BODY, Semibold, t.text);
        let free = format!("{} free", size_text(st.free));
        let fw = ui.width(&free, T_SMALL, Regular);
        ui.label(&free, x + w - 18.0 - fw, y + 28.0, T_SMALL, Regular, t.text2);
        let bar = r(x + 18.0, y + 40.0, w - 36.0, 8.0);
        ui.fill(bar, 4.0, t.hover);
        let mut bx = bar.x;
        let parts = [("System", st.runtime, t.accent), ("Environments", st.envs, t.warn), ("Drive D:", st.shared, t.ok), ("Backups", st.backups, t.text2)];
        let mut lx = bar.x;
        for (n, v, c) in parts {
            let pw = bar.w * v as f32 / used.max(1) as f32;
            ui.fill(r(bx, bar.y, pw, 8.0), 0.0, c);
            bx += pw;
            let text = format!("{n} {}", size_text(v));
            let tw = ui.width(&text, T_SMALL - 0.5, Regular);
            if lx + tw + 14.0 < x + w - 10.0 {
                ui.fill(r(lx, y + 65.0, 8.0, 8.0), 4.0, c);
                ui.label(&text, lx + 13.0, y + 73.0, T_SMALL - 0.5, Regular, t.text2);
                lx += tw + 28.0;
            }
        }
        y += 104.0;
        let tabs = ["Drive D:", "Drive C:", "Phone", "Backups"];
        if let Some(i) = ui.tabs(x, y, w, &tabs, self.file_tab) {
            self.file_tab = i;
            self.dir = self.file_root();
        }
        y += 48.0;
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
        } else if self.file_tab == 0 && ui.button(r(x, y, 140.0, 38.0), "download", "Import file", Kind::Secondary) {
            self.cmds.push(HostCmd::PickFile(Pick::Program));
        }
        if rel.is_empty() && self.file_tab == 0 {
            y += 50.0;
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
            ui.label_center(if self.file_tab == 3 { "No backups yet" } else { "This folder is empty" }, r(x, y + 24.0, w, 24.0), T_BODY, Regular, t.text2);
            return y + 70.0;
        }
        for (is_file, name, size, path) in list.into_iter().take(500) {
            let c = r(x, y, w, 50.0);
            y += 54.0;
            if !ui.visible(c) {
                continue;
            }
            let program = is_file && program_file(&path);
            let more = match self.file_tab {
                0 | 3 => ui.menu_button(&format!("f-{name}"), r(c.right() - 44.0, c.y + 5.0, 40.0, 40.0), "more", &[("Save to phone".into(), false), ("Delete".into(), false)]),
                _ => None,
            };
            let hit = ui.tap(c);
            if ui.held(c) {
                ui.fill(c, 6.0, t.hover);
            }
            ui.icon(
                if !is_file {
                    "folder"
                } else if program {
                    "window"
                } else {
                    "doc"
                },
                !is_file,
                x + 10.0,
                c.y + 14.0,
                22.0,
                if is_file && !program { t.text2 } else { t.accent },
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
                    ui.scroll_top("page");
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
        const S: [(&str, &str); 10] = [
            ("brush", "Appearance"),
            ("apps", "Applications"),
            ("runtime", "Runtime"),
            ("image", "Graphics"),
            ("speaker", "Audio"),
            ("cursor", "Input"),
            ("storage", "Storage"),
            ("speed", "Performance"),
            ("tune", "Advanced"),
            ("info", "About WinOS"),
        ];
        let t = ui.th;
        y = head(ui, x, y, w, "Settings");
        // Category chips wrap onto as many lines as needed.
        let mut cx = x;
        for (i, (icon, name)) in S.iter().enumerate() {
            let cw = ui.width(name, T_BODY, Regular) + 50.0;
            if cx + cw > x + w && cx > x {
                cx = x;
                y += 46.0;
            }
            let a = r(cx, y, cw, 38.0);
            let on = i == self.section;
            if ui.tap(a) {
                self.section = i;
            }
            ui.fill(a, 19.0, if on { t.accent } else { t.card });
            if !on {
                ui.stroke(a, 19.0, t.border);
            }
            let c = if on { t.on_accent } else { t.text };
            ui.icon(icon, false, a.x + 13.0, a.y + 10.0, 18.0, c);
            ui.label(name, a.x + 37.0, a.y + 24.0, T_BODY, Regular, c);
            cx += cw + 8.0;
        }
        y += 58.0;
        let old = self.snap.state.settings.clone();
        let mut s = old.clone();
        y = match self.section {
            0 => {
                let (c, h) = ui.row(x, y, w, if t.dark { "moon" } else { "sun" }, "Theme", "", 180.0);
                if let Some(i) = ui.dropdown("theme", c, &labels(Theme::ALL, Theme::label), at(Theme::ALL, &s.theme)) {
                    s.theme = Theme::ALL[i];
                }
                y += h;
                y + ui.toggle_row(x, y, w, "list", "Show applications as a list", "", &mut s.list_view)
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
        let text = "WinOS is an independent app. It is not made or endorsed by Microsoft or by the Winlator project.\n\nIt runs Windows programs with these open-source components:\n\nWine 10.10 (LGPL 2.1) · Box64 (MIT) · GNU C Library (LGPL 2.1) · Mesa Turnip (MIT) · DXVK (zlib) · VKD3D (LGPL 2.1) · GStreamer, GnuTLS, X.Org and other libraries · Liberation fonts (OFL 1.1) · Inter (OFL 1.1) · Fluent UI System Icons (MIT)\n\nThe builds of Wine, Box64 and the libraries come from the Winlator project (LGPL 2.1). License texts and source links are in docs/LICENSES.md of the WinOS source code.";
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
        let miss = if self.snap.ready { self.svc.verify_runtime() } else { vec![] };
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
                if d.turnip() { 0 } else { 1 },
                "3D graphics",
                if d.turnip() {
                    format!("{gpu}. DirectX 9 to 12 through Vulkan")
                } else {
                    format!("{gpu}. Desktop programs work, 3D games do not. 3D needs a Qualcomm Adreno 6xx or newer")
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
        for (s, k, v) in checks {
            let (icon, c) = [("check", t.ok), ("warning", t.warn), ("error", t.bad)][s];
            let vh = ui.para_height(&v, w - 72.0, T_SMALL + 0.5);
            let a = r(x, y, w, vh + 42.0);
            ui.card(a);
            ui.icon(icon, true, x + 18.0, y + a.h / 2.0 - 11.0, 22.0, c);
            ui.label(k, x + 56.0, y + 26.0, T_BODY, Semibold, t.text);
            ui.para(&v, x + 56.0, y + 32.0, w - 72.0, T_SMALL + 0.5, t.text2);
            y += a.h + 6.0;
        }
        y += 8.0;
        if !d.model.is_empty() {
            let (_, h) = ui.row(x, y, w, "info", &d.model, &format!("Android {}", d.android), 0.0);
            y += h;
        }
        let (label, icon) = if self.snap.ready { ("Test Windows support", "play") } else { ("Set up now", "download") };
        if arm || cfg!(not(target_os = "android")) {
            if ui.button(r(x, y + 4.0, w.min(260.0), 40.0), icon, label, Kind::Primary) {
                let r = if self.snap.ready { self.svc.test_start() } else { self.svc.install_runtime() };
                self.check(ui, r);
            }
            y += 50.0;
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
        let log = std::fs::read(self.svc.paths.logs().join("last-run.log")).unwrap_or_default();
        if !log.is_empty() {
            y = group(ui, x, y, "Last log");
            let text = String::from_utf8_lossy(&log[log.len().saturating_sub(3000)..]).into_owned();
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
