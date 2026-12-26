//! Shortcuts, their menus, and the settings of desktop, Dashboard and taskbar.
use crate::app::{section, Act, App, Dialog, HostCmd, Page, Pick};
use crate::canvas::*;
use crate::screens::{ago, at, group, labels};
use crate::text::Weight::{Regular, Semibold};
use crate::ui::*;
use winos_runtime::core::model::*;

/// Entries of the menus that a long press opens.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Do {
    Open(String),
    Pin(String, bool),
    Rename(String),
    Hide(String, bool),
    Remove(String),
    Properties(String),
    Minimize(Page),
    Close(Page),
    AddApp,
    /// Opens the desktop settings at one of their tabs.
    Personalize(usize),
    Dashboard(bool),
    Collapse(bool),
    MoveDashboard,
    Labels(bool),
}
/// Tabs of the desktop settings.
const TABS: [&str; 4] = ["Icons", "Dashboard", "Taskbar", "Layout"];
/// Place of the desktop settings in the list of categories.
pub(crate) const DESKTOP: usize = 10;

impl App {
    // ---- keys of shortcuts -----------------------------------------------
    pub(crate) fn desk_set(&mut self, f: impl FnOnce(&mut Desktop)) {
        self.svc.update(|s| f(&mut s.settings.desktop));
        self.snap = self.svc.snapshot();
    }
    pub(crate) fn key_exists(&self, key: &str) -> bool {
        section(key).is_some() || key_app(key).is_some_and(|id| self.snap.state.app(id).is_some())
    }
    /// Name of the section or program itself.
    fn own_name(&self, key: &str) -> String {
        match (section(key), key_app(key)) {
            (Some(s), _) if key != "add" => s.2.into(),
            (Some(_), _) => "Add app".into(),
            (_, Some(id)) => self.snap.state.app(id).map_or(String::new(), |a| a.name.clone()),
            _ => String::new(),
        }
    }
    pub(crate) fn shortcut_name(&self, key: &str) -> String {
        self.snap.state.settings.desktop.names.get(key).cloned().unwrap_or_else(|| self.own_name(key))
    }
    /// Name in the taskbar, where "Applications" is too long.
    pub(crate) fn bar_name(&self, key: &str) -> String {
        if key == "apps" {
            "Apps".into()
        } else {
            self.own_name(key)
        }
    }
    pub(crate) fn key_icon(&mut self, ui: &mut Ui, key: &str, a: R) {
        if let Some((_, icon, _)) = section(key) {
            ui.section_icon(icon, a);
        } else if let Some(id) = key_app(key) {
            let name = self.own_name(key);
            self.app_icon(ui, id, &name, a);
        }
    }
    /// What a tap on a shortcut does.
    pub(crate) fn open_key(&mut self, ui: &mut Ui, key: &str) {
        if let Some((p, ..)) = section(key) {
            self.show(&p);
        } else if let Some(id) = key_app(key) {
            self.launch(ui, id);
        }
    }

    // ---- menus -----------------------------------------------------------
    fn open_context(&mut self, ui: &mut Ui, at: R, title: &str, items: Vec<(&str, Do)>) {
        ui.open_menu("context", at, title, items.iter().map(|i| (i.0.to_string(), false)).collect());
        self.menu = items.into_iter().map(|i| i.1).collect();
    }
    pub(crate) fn icon_menu(&mut self, ui: &mut Ui, at: R, key: &str) {
        let k = || key.to_string();
        let pinned = self.snap.state.settings.desktop.pins.iter().any(|p| p == key);
        let title = self.shortcut_name(key);
        let items = vec![
            ("Open", Do::Open(k())),
            (if pinned { "Unpin from taskbar" } else { "Pin to taskbar" }, Do::Pin(k(), !pinned)),
            ("Rename", Do::Rename(k())),
            ("Hide from desktop", Do::Hide(k(), true)),
            ("Remove shortcut", Do::Remove(k())),
            ("Properties", Do::Properties(k())),
        ];
        self.open_context(ui, r(at.x, at.y, at.w.max(170.0), at.h - 18.0), &title, items);
    }
    pub(crate) fn bar_menu(&mut self, ui: &mut Ui, at: R, key: &str) {
        let pinned = self.snap.state.settings.desktop.pins.iter().any(|p| p == key);
        let title = self.own_name(key);
        let mut items = vec![("Open", Do::Open(key.into()))];
        if let Some((p, ..)) = section(key) {
            if self.wins.iter().any(|w| crate::app::group(&w.page) == &p) {
                items.extend([("Minimize window", Do::Minimize(p.clone())), ("Close window", Do::Close(p))]);
            }
        }
        items.push((if pinned { "Unpin from taskbar" } else { "Pin to taskbar" }, Do::Pin(key.into(), !pinned)));
        items.push(("Taskbar settings", Do::Personalize(2)));
        self.open_context(ui, at, &title, items);
    }
    pub(crate) fn desk_menu(&mut self, ui: &mut Ui, at: R) {
        let d = self.snap.state.settings.desktop.clone();
        let items = vec![
            ("Add app", Do::AddApp),
            (if d.dashboard { "Hide Dashboard" } else { "Show Dashboard" }, Do::Dashboard(!d.dashboard)),
            (if d.labels { "Hide taskbar names" } else { "Show taskbar names" }, Do::Labels(!d.labels)),
            ("Manage shortcuts", Do::Personalize(0)),
            ("Personalize", Do::Personalize(3)),
        ];
        self.open_context(ui, at, "Desktop", items);
    }
    pub(crate) fn dash_menu(&mut self, ui: &mut Ui, at: R) {
        let c = self.snap.state.settings.desktop.collapsed;
        let items = vec![
            (if c { "Expand" } else { "Collapse" }, Do::Collapse(!c)),
            ("Move to the other side", Do::MoveDashboard),
            ("Choose sections", Do::Personalize(1)),
            ("Hide Dashboard", Do::Dashboard(false)),
        ];
        self.open_context(ui, at, "Dashboard", items);
    }
    /// Carries out the entry that was chosen in a menu.
    pub(crate) fn context(&mut self, ui: &mut Ui) {
        let Some(d) = ui.take_pick("context").and_then(|i| self.menu.get(i).cloned()) else { return };
        match d {
            Do::Open(k) => self.open_key(ui, &k),
            Do::Pin(k, on) => self.desk_set(|d| d.pin(&k, on)),
            Do::Rename(key) => self.dialog = Some(Dialog::RenameShortcut { name: self.shortcut_name(&key), key }),
            Do::Hide(k, on) => {
                self.desk_set(|d| d.hide(&k, on));
                ui.toast("Hidden. Settings > Desktop shows it again", true);
            }
            Do::Remove(k) => {
                self.desk_set(|d| d.remove(&k));
                ui.toast("Shortcut removed. Nothing was uninstalled", true);
            }
            Do::Properties(k) => self.dialog = Some(self.properties(&k)),
            Do::Minimize(p) => self.minimize(ui, &p),
            Do::Close(p) => self.close(ui, &p),
            Do::AddApp => self.cmds.push(HostCmd::PickFile(Pick::Program)),
            Do::Personalize(tab) => {
                self.open_section(DESKTOP);
                self.desk_tab = tab;
            }
            Do::Dashboard(on) => {
                self.desk_set(|d| d.dashboard = on);
                if !on {
                    ui.toast("Hidden. Hold a finger on the desktop to show it again", true);
                }
            }
            Do::Collapse(on) => self.desk_set(|d| d.collapsed = on),
            Do::MoveDashboard => self.desk_set(|d| d.side = if d.side == DashSide::After { DashSide::Before } else { DashSide::After }),
            Do::Labels(on) => self.desk_set(|d| d.labels = on),
        }
    }
    fn properties(&self, key: &str) -> Dialog {
        let app = key_app(key).and_then(|id| self.snap.state.app(id));
        let body = match app {
            Some(a) => {
                let env = self.snap.state.env(&a.env_id).map_or("Missing", |e| &e.name);
                let file = if self.svc.app_exists(a) { "Found" } else { "Missing" };
                let arch = if a.arch.is_empty() { "Unknown" } else { &a.arch };
                format!("Program: {}\nLocation: {}\nFile: {file}\nType: {}, {arch}\nEnvironment: {env}\nLast opened: {}", a.name, a.path, a.kind.label(), ago(a.last_run))
            }
            None => format!("Section of WinOS: {}", section(key).map_or("", |s| s.2)),
        };
        Dialog::Properties { title: self.shortcut_name(key), body, app: app.map(|a| a.id.clone()) }
    }

    // ---- settings --------------------------------------------------------
    /// Row of a shortcut or taskbar button with its icon, two arrows and a menu.
    fn key_row(&mut self, ui: &mut Ui, x: f32, y: f32, w: f32, key: &str, name: &str, sub: &str) -> (bool, bool, R) {
        let t = ui.th;
        ui.card(r(x, y, w, 52.0));
        self.key_icon(ui, key, r(x + 12.0, y + 11.0, 30.0, 30.0));
        let b = x + w - 124.0;
        let ty = if sub.is_empty() { 32.0 } else { 24.0 };
        ui.label_fit(name, x + 54.0, y + ty, T_BODY, Regular, t.text, b - x - 58.0);
        ui.label_fit(sub, x + 54.0, y + 41.0, T_SMALL, Regular, t.text2, b - x - 58.0);
        let up = ui.icon_button(r(b, y + 6.0, 40.0, 40.0), "up", false, t.text2);
        let down = ui.icon_button(r(b + 40.0, y + 6.0, 40.0, 40.0), "down", false, t.text2);
        (up, down, r(b + 80.0, y + 6.0, 40.0, 40.0))
    }
    pub(crate) fn desktop_settings(&mut self, ui: &mut Ui, x: f32, mut y: f32, w: f32, d: &mut Desktop) -> f32 {
        if let Some(i) = ui.tabs("desk-tabs", x, y, w, &TABS, self.desk_tab) {
            self.desk_tab = i;
        }
        y += 52.0;
        match self.desk_tab {
            0 => self.icon_settings(ui, x, y, w, d),
            1 => {
                y += ui.toggle_row(x, y, w, "speed", "Show Dashboard", "Panels with programs and the state of WinOS", &mut d.dashboard);
                if !d.dashboard {
                    return y;
                }
                y += ui.toggle_row(x, y, w, "down", "Collapse Dashboard", "Only its heading stays on the desktop", &mut d.collapsed);
                let (c, h) = ui.row(x, y, w, "window", "Position", "", 210.0);
                if let Some(i) = ui.dropdown("dash-side", c, &labels(DashSide::ALL, DashSide::label), at(DashSide::ALL, &d.side)) {
                    d.side = DashSide::ALL[i];
                }
                y = group(ui, x, y + h + 4.0, "Sections");
                y += ui.toggle_row(x, y, w, "add", "Add App card", "Only while your library is empty", &mut d.add_card);
                y += ui.toggle_row(x, y, w, "play", "Last program", "", &mut d.recent);
                y += ui.toggle_row(x, y, w, "box", "Wine status", "", &mut d.wine);
                y += ui.toggle_row(x, y, w, "speed", "Graphics status", "", &mut d.graphics);
                y += ui.toggle_row(x, y, w, "storage", "Storage status", "", &mut d.storage);
                y + ui.toggle_row(x, y, w, "history", "Recent activity", "In landscape", &mut d.activity)
            }
            2 => self.bar_settings(ui, x, y, w, d),
            _ => {
                let (c, h) = ui.row(x, y, w, "fullscreen", "Desktop layout", "Portrait puts everything in one column, landscape puts the Dashboard beside the icons", 190.0);
                if let Some(i) = ui.dropdown("desk-layout", c, &labels(DeskLayout::ALL, DeskLayout::label), at(DeskLayout::ALL, &d.layout)) {
                    d.layout = DeskLayout::ALL[i];
                }
                y += h;
                let (c, h) = ui.row(x, y, w, "window", "Window size", "How windows open. You can move and resize them on a wide display", 190.0);
                if let Some(i) = ui.dropdown("desk-windows", c, &labels(WindowFit::ALL, WindowFit::label), at(WindowFit::ALL, &d.windows)) {
                    d.windows = WindowFit::ALL[i];
                    self.full = d.windows == WindowFit::Full;
                    // Windows that are open follow at once.
                    let full = self.full;
                    self.wins.iter_mut().for_each(|w| (w.max, w.at) = (full, [None; 2]));
                }
                y += h;
                let (c, h) = ui.row(x, y, w, "refresh", "Restore all defaults", "Desktop, Dashboard and taskbar. Programs stay", 100.0);
                if ui.button(c, "", "Restore", Kind::Secondary) {
                    self.ask_restore(true);
                }
                y + h
            }
        }
    }
    fn ask_restore(&mut self, all: bool) {
        let (title, what) =
            if all { ("Restore the desktop?", "Icons, Dashboard, taskbar and layout") } else { ("Restore the icons?", "All shortcuts, their names, order and size") };
        self.dialog = Some(Dialog::Confirm {
            title: title.into(),
            body: format!("{what} become as they were at first. Your programs and files are not touched."),
            yes: "Restore".into(),
            act: Act::RestoreDesktop(all),
        });
    }
    fn icon_settings(&mut self, ui: &mut Ui, x: f32, mut y: f32, w: f32, d: &mut Desktop) -> f32 {
        let apps = self.snap.state.apps.clone();
        y += ui.toggle_row(x, y, w, "grid", "Show desktop icons", "", &mut d.icons);
        let (c, h) = ui.row(x, y, w, "image", "Icon size", "", 130.0);
        if let Some(i) = ui.dropdown("icon-size", c, &labels(IconSize::ALL, IconSize::label), at(IconSize::ALL, &d.icon_size)) {
            d.icon_size = IconSize::ALL[i];
        }
        y += h;
        let (c, h) = ui.row(x, y, w, "tune", "Icon spacing", "", 130.0);
        if let Some(i) = ui.dropdown("icon-space", c, &labels(IconSpacing::ALL, IconSpacing::label), at(IconSpacing::ALL, &d.spacing)) {
            d.spacing = IconSpacing::ALL[i];
        }
        y = group(ui, x, y + h + 4.0, "Shortcuts");
        let keys = d.shortcuts(&apps);
        for (i, k) in keys.iter().enumerate() {
            let hidden = d.hidden.contains(k);
            let name = d.names.get(k).cloned().unwrap_or_else(|| self.own_name(k));
            let (up, down, more) = self.key_row(ui, x, y, w, k, &name, if hidden { "Hidden" } else { "" });
            if up && i > 0 {
                d.move_before(&apps, k, Some(&keys[i - 1]));
            } else if down && i + 1 < keys.len() {
                d.move_before(&apps, k, keys.get(i + 2).map(String::as_str));
            }
            let pinned = d.pins.contains(k);
            let items = [
                if hidden { "Show on desktop" } else { "Hide from desktop" },
                if pinned { "Unpin from taskbar" } else { "Pin to taskbar" },
                "Rename",
                "Remove shortcut",
                "Properties",
            ];
            match ui.menu_button(&format!("sc-{k}"), more, "more", &items.map(|s| (s.to_string(), false))) {
                Some(0) => d.hide(k, !hidden),
                Some(1) => d.pin(k, !pinned),
                Some(2) => self.dialog = Some(Dialog::RenameShortcut { name, key: k.clone() }),
                Some(3) => d.remove(k),
                Some(4) => self.dialog = Some(self.properties(k)),
                _ => {}
            }
            y += 52.0 + GAP_ROW;
        }
        let missing = d.missing(&apps);
        if !missing.is_empty() {
            y = group(ui, x, y + 4.0, "Add shortcut");
            for k in &missing {
                let c = r(x, y, w, 48.0);
                if ui.tap_card(c) {
                    d.add(k);
                }
                self.key_icon(ui, k, r(x + 12.0, y + 9.0, 30.0, 30.0));
                let name = self.own_name(k);
                ui.label_fit(&name, x + 54.0, y + 30.0, T_BODY, Regular, ui.th.text, w - 100.0);
                ui.icon("add", false, c.right() - 34.0, y + 14.0, 20.0, ui.th.text2);
                y += 48.0 + GAP_ROW;
            }
        }
        let (c, h) = ui.row(x, y + 4.0, w, "refresh", "Default layout", "Brings back every shortcut and the original order", 100.0);
        if ui.button(c, "", "Restore", Kind::Secondary) {
            self.ask_restore(false);
        }
        y + 4.0 + h
    }
    fn bar_settings(&mut self, ui: &mut Ui, x: f32, mut y: f32, w: f32, d: &mut Desktop) -> f32 {
        y += ui.toggle_row(x, y, w, "list", "Show names", "Off shows only icons. Hold a button to see its full name", &mut d.labels);
        let (c, h) = ui.row(x, y, w, "image", "Icon size", "", 130.0);
        if let Some(i) = ui.dropdown("bar-size", c, &labels(IconSize::ALL, IconSize::label), at(IconSize::ALL, &d.bar_size)) {
            d.bar_size = IconSize::ALL[i];
        }
        y += h;
        y += ui.toggle_row(x, y, w, "window", "Mark open windows", "A line below the active one, a dot below the others", &mut d.marks);
        y = group(ui, x, y + 4.0, "Pinned");
        let t = ui.th;
        let pins: Vec<String> = d.pins.iter().filter(|k| self.key_exists(k)).cloned().collect();
        if pins.is_empty() {
            ui.label("Nothing is pinned", x + 2.0, y + 18.0, T_BODY, Regular, t.text2);
            y += 34.0;
        }
        for k in &pins {
            let name = self.own_name(k);
            let (up, down, out) = self.key_row(ui, x, y, w, k, &name, "");
            if up || down {
                d.move_pin(k, down);
            }
            if ui.icon_button(out, "close", false, t.text2) {
                d.pin(k, false);
            }
            y += 52.0 + GAP_ROW;
        }
        let keys = SECTIONS.iter().map(|s| s.to_string()).chain(self.snap.state.apps.iter().map(|a| format!("app:{}", a.id)));
        let rest: Vec<String> = keys.filter(|k| !d.pins.contains(k)).collect();
        if !rest.is_empty() {
            y = group(ui, x, y + 4.0, "Pin to taskbar");
            for k in &rest {
                let c = r(x, y, w, 48.0);
                if ui.tap_card(c) {
                    d.pin(k, true);
                }
                self.key_icon(ui, k, r(x + 12.0, y + 9.0, 30.0, 30.0));
                let name = self.own_name(k);
                ui.label_fit(&name, x + 54.0, y + 30.0, T_BODY, Semibold, t.text, w - 100.0);
                ui.icon("add", false, c.right() - 34.0, y + 14.0, 20.0, t.text2);
                y += 48.0 + GAP_ROW;
            }
        }
        y
    }
}
