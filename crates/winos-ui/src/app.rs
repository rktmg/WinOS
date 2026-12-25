//! Application state, navigation, dialogs and the running-app view.
use crate::canvas::*;
use crate::play::{self, Controls, Mouse, Pads, Phase as TouchPhase, Touch};
use crate::text::Weight::{Regular, Semibold};
use crate::ui::*;
use std::collections::HashMap;
use std::fs::File;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use winos_runtime::core::model::*;
use winos_runtime::gamepad::Pad;
use winos_runtime::service::{Draft, Outcome, Service, Snapshot};
use winos_runtime::session::{Phase, Session};
use winos_runtime::xserver::{keys, Input};

/// Why a file is being picked.
#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    Program,
    Icon(String),
    Backup,
    Component,
}
/// Requests to the platform.
#[derive(Clone, Debug, PartialEq)]
pub enum HostCmd {
    PickFile(Pick),
    SaveFile(PathBuf),
    Keyboard(bool),
    KeepAwake(bool),
    /// Lets an app session use the whole landscape screen.
    Landscape(bool),
    /// Tells the system that a Windows app is running, so it is not stopped in the background.
    Foreground(Option<String>),
    CopyText(String),
    ShareText(String),
    Shortcut {
        id: String,
        name: String,
    },
    StorageAccess,
    Rumble(u32),
    /// Locks a physical mouse to the app, for games that turn the camera with it.
    CaptureMouse(bool),
    /// Colour of the system bar icons.
    Bars {
        dark: bool,
    },
    Leave,
}
#[derive(Debug)]
pub enum HostEvent {
    Touch(Touch),
    Text(String),
    Backspace,
    Enter,
    /// Hardware key with Android's code and the character it types.
    Key {
        code: i32,
        down: bool,
        ch: Option<char>,
    },
    Back,
    /// Mouse position in dp.
    MouseAt(f32, f32),
    MouseBy(f32, f32),
    MouseButton(u8, bool),
    Wheel(f32),
    Pad {
        slot: usize,
        name: Option<String>,
        pad: Pad,
    },
    Picked {
        pick: Pick,
        name: String,
        file: File,
    },
    Clipboard(String),
    Dark(bool),
    /// Top, right, bottom, left in dp.
    Insets([f32; 4]),
    KeyboardHeight(f32),
    Pause,
    Resume,
    Launch(String),
}
#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    Home,
    Apps,
    Add,
    Runtime,
    Files,
    Settings,
    Diagnostics,
    App(String),
}
impl Page {
    pub fn from_name(s: &str) -> Page {
        match s {
            "apps" => Page::Apps,
            "add" => Page::Add,
            "runtime" => Page::Runtime,
            "files" => Page::Files,
            "settings" => Page::Settings,
            "diagnostics" => Page::Diagnostics,
            s if s.starts_with("app:") => Page::App(s[4..].into()),
            _ => Page::Home,
        }
    }
}
pub(crate) const NAV: [(Page, &str, &str); 7] = [
    (Page::Home, "home", "Home"),
    (Page::Apps, "apps", "Applications"),
    (Page::Add, "add", "Add application"),
    (Page::Runtime, "runtime", "Runtime"),
    (Page::Files, "folder", "Files"),
    (Page::Settings, "settings", "Settings"),
    (Page::Diagnostics, "pulse", "Diagnostics"),
];

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Act {
    RemoveApp(String),
    DeleteEnv(String),
    ResetEnv(String),
    DeleteFile(PathBuf),
    Reinstall,
}
pub(crate) enum Dialog {
    Confirm {
        title: String,
        body: String,
        yes: String,
        act: Act,
    },
    Message {
        title: String,
        body: String,
    },
    NewEnv(String),
    /// Edits a name/value pair: environment variables or DLL overrides.
    Pair {
        dll: bool,
        app: Option<String>,
        name: String,
        value: String,
    },
    Installed {
        list: Vec<(String, String, String, bool)>,
        env: String,
    },
    More,
    Rename {
        id: String,
        name: String,
    },
}
/// Height of the bar at the bottom of a phone screen.
const TASKBAR: f32 = 60.0;

pub struct App {
    pub(crate) svc: Arc<Service>,
    pub(crate) snap: Snapshot,
    rev: u64,
    ui: Option<Ui>,
    pub(crate) page: Page,
    back: Vec<Page>,
    pub(crate) dialog: Option<Dialog>,
    pub(crate) draft: Option<Draft>,
    pub(crate) search: String,
    /// Search on the home page.
    pub(crate) find: String,
    /// A settings category is open. Wide screens show the list and the category side by side.
    pub(crate) settings_open: bool,
    pub(crate) filter: usize,
    pub(crate) section: usize,
    pub(crate) file_tab: usize,
    pub(crate) dir: PathBuf,
    pub(crate) phone: Option<PathBuf>,
    pub(crate) add_env: String,
    icons: HashMap<String, Option<Image>>,
    pub(crate) cmds: Vec<HostCmd>,
    dark: bool,
    insets: [f32; 4],
    kb: f32,
    // Running app
    mouse: Mouse,
    pads: Pads,
    bar: bool,
    tasks: bool,
    typing: bool,
    sticky: Vec<u8>,
    ending: bool,
    awake: bool,
    clock: f32,
    first: Option<i32>,
    bars: Option<bool>,
    captured: bool,
}

impl App {
    pub fn new(svc: Arc<Service>, w: i32, h: i32, scale: f32, phone: Option<PathBuf>) -> Self {
        let snap = svc.snapshot();
        Self {
            dir: svc.paths.shared(),
            svc,
            snap,
            rev: 0,
            ui: Some(Ui::new(w, h, scale)),
            page: Page::Home,
            back: vec![],
            dialog: None,
            draft: None,
            search: String::new(),
            find: String::new(),
            settings_open: false,
            filter: 0,
            section: 0,
            file_tab: 0,
            phone,
            add_env: DEFAULT_ENV.into(),
            icons: HashMap::new(),
            cmds: vec![],
            dark: false,
            insets: [0.0; 4],
            kb: 0.0,
            mouse: Mouse::new(),
            pads: Pads::new(),
            bar: false,
            tasks: false,
            typing: false,
            sticky: vec![],
            ending: false,
            awake: false,
            clock: 0.0,
            first: None,
            bars: None,
            captured: false,
        }
    }
    pub fn resize(&mut self, w: i32, h: i32, scale: f32) {
        self.ui.as_mut().unwrap().resize(w, h, scale);
    }
    pub fn canvas(&self) -> &Canvas {
        &self.ui.as_ref().unwrap().cv
    }
    #[cfg(test)]
    pub fn ui_state(&self) -> (Option<u64>, Option<Vec<String>>, Vec<String>) {
        self.ui.as_ref().unwrap().state()
    }
    #[cfg(test)]
    pub fn hits(&self) -> Vec<R> {
        self.ui.as_ref().unwrap().hits.clone()
    }
    pub fn set_phone(&mut self, p: Option<PathBuf>) {
        self.phone = p;
    }
    pub fn take_cmds(&mut self) -> Vec<HostCmd> {
        std::mem::take(&mut self.cmds)
    }
    pub fn go(&mut self, p: Page) {
        if self.page != p {
            self.settings_open &= p != Page::Settings;
            self.back.push(std::mem::replace(&mut self.page, p));
            self.back.truncate(20);
            self.ui.as_mut().into_iter().for_each(|u| u.scroll_top("page"));
        }
    }
    /// Whether the interface shows something new without any input.
    pub fn stale(&self) -> bool {
        self.svc.revision() != self.rev
    }
    /// Where the guest picture goes, in dp. `None` while no app is visible.
    pub fn guest_view(&self) -> Option<R> {
        let s = self.svc.session()?;
        (s.phase() == Phase::Running).then_some(self.mouse.view)
    }
    pub(crate) fn check<T>(&self, ui: &mut Ui, r: winos_runtime::core::Result<T>) -> Option<T> {
        match r {
            Ok(v) => Some(v),
            Err(e) => {
                ui.toast(e.to_string(), false);
                None
            }
        }
    }
    pub(crate) fn launch(&mut self, ui: &mut Ui, id: &str) {
        let r = self.svc.launch(id);
        if self.check(ui, r).is_some() {
            self.session_started();
        }
    }
    pub(crate) fn tool(&mut self, ui: &mut Ui, title: &str, env: &str, argv: &[&str]) {
        let r = self.svc.launch_tool(title, env, argv);
        if self.check(ui, r).is_some() {
            self.session_started();
        }
    }
    fn session_started(&mut self) {
        (self.bar, self.tasks, self.typing, self.ending) = (false, false, false, false);
        let set = &self.snap.state.settings;
        self.mouse.mode = set.pointer;
        self.mouse.speed = set.pointer_speed as f32 / 100.0;
        self.pads.set_kind(if set.show_controls { Controls::Gamepad } else { Controls::Off }, &mut vec![]);
        self.awake = set.keep_awake;
        if self.awake {
            self.cmds.push(HostCmd::KeepAwake(true));
        }
        let title = self.svc.session().map(|s| s.launch.title.clone()).unwrap_or_default();
        self.cmds.extend([HostCmd::Landscape(true), HostCmd::Foreground(Some(title))]);
    }

    pub(crate) fn icon_of(&mut self, id: &str) -> Option<&Image> {
        let file = self.svc.icon_file(id);
        self.icons
            .entry(id.to_string())
            .or_insert_with(|| {
                let d = std::fs::read(file).ok()?;
                if d.starts_with(b"\x89PNG") {
                    return Image::from_png(&d);
                }
                let n = |i: usize| Some(u32::from_le_bytes(d.get(i..i + 4)?.try_into().ok()?));
                Image::from_rgba(n(0)?, n(4)?, d.get(8..)?)
            })
            .as_ref()
    }
    /// App tile icon, or a letter on a colour derived from the name.
    pub(crate) fn app_icon(&mut self, ui: &mut Ui, id: &str, name: &str, a: R) {
        if let Some(i) = self.icon_of(id).cloned() {
            ui.image(&i, a, a.w * 0.12);
            return;
        }
        letter_icon(ui, name, a);
    }
    /// Opens a settings category.
    pub(crate) fn open_section(&mut self, i: usize) {
        self.go(Page::Settings);
        (self.section, self.settings_open) = (i, true);
    }

    // ---- frame -----------------------------------------------------------
    /// Handles input and draws one frame. Returns true when another frame should follow at once.
    pub fn frame(&mut self, events: Vec<HostEvent>, dt: f32) -> bool {
        let mut ui = self.ui.take().unwrap();
        self.clock += dt;
        let rev = self.svc.revision();
        if rev != self.rev {
            self.rev = rev;
            self.snap = self.svc.snapshot();
        }
        let theme = match self.snap.state.settings.theme {
            Theme::Light => LIGHT,
            Theme::Dark => DARK,
            Theme::System if self.dark => DARK,
            Theme::System => LIGHT,
        };
        ui.th = theme;
        if self.bars.replace(theme.dark) != Some(theme.dark) {
            self.cmds.push(HostCmd::Bars { dark: theme.dark });
        }
        let session = self.svc.session().filter(|s| s.phase() != Phase::Ended);
        let mut evs = vec![];
        let mut out = vec![];
        for e in events {
            self.host_event(&mut ui, e, session.as_deref(), &mut evs, &mut out);
        }
        ui.begin(&evs, dt);
        match &session {
            Some(s) => self.session_view(&mut ui, s, &mut out),
            None => {
                self.finish_session(&mut ui);
                self.main_view(&mut ui);
            }
        }
        if let Some(s) = &session {
            out.into_iter().for_each(|i| s.x.input(i));
            if let Some(p) = &s.pads {
                if self.pads.kind == Controls::Gamepad {
                    p.connect(0, Some("WinOS controls".into()));
                    p.update(0, self.pads.pad);
                }
                p.take_rumble().iter().for_each(|r| self.cmds.push(HostCmd::Rumble(r.3.min(1000))));
            }
            if let Some(t) = s.x.take_clipboard().filter(|t| !t.is_empty()) {
                self.cmds.push(HostCmd::CopyText(t));
            }
        }
        ui.end();
        let playing = session.is_some_and(|s| s.phase() == Phase::Running);
        let capture = playing && !self.bar && !self.tasks && self.mouse.mode == PointerMode::Trackpad;
        if capture != self.captured {
            self.captured = capture;
            self.cmds.push(HostCmd::CaptureMouse(capture));
        }
        if let Some(k) = ui.keyboard.take() {
            self.cmds.push(HostCmd::Keyboard(k));
        }
        let busy = ui.busy;
        self.ui = Some(ui);
        busy
    }
    fn host_event(&mut self, ui: &mut Ui, e: HostEvent, s: Option<&Session>, evs: &mut Vec<Event>, out: &mut Vec<Input>) {
        let playing = s.is_some_and(|s| s.phase() == Phase::Running);
        let covered = self.bar || self.tasks;
        match e {
            HostEvent::Touch(t) => {
                let (w, h) = ui.size();
                let on_ui = !playing || covered || self.handle(w).contains(t.x, t.y) || (self.typing && t.y > self.keys_y(h));
                if on_ui || self.first == Some(t.finger) {
                    // The interface follows one finger.
                    match t.phase {
                        TouchPhase::Down if self.first.is_none() => {
                            self.first = Some(t.finger);
                            evs.push(Event::Down(t.x, t.y));
                        }
                        TouchPhase::Move if self.first == Some(t.finger) => evs.push(Event::Move(t.x, t.y)),
                        TouchPhase::Up if self.first == Some(t.finger) => {
                            self.first = None;
                            evs.push(Event::Up(t.x, t.y));
                        }
                        _ => {}
                    }
                } else if !self.pads.touch(t, w, h, out) {
                    self.mouse.touch(t, out);
                }
            }
            HostEvent::Text(t) if playing && !covered => play::type_text(&t, &mut self.sticky, out),
            HostEvent::Text(t) => evs.push(Event::Text(t)),
            HostEvent::Backspace if playing => out.extend([Input::Key(22, true), Input::Key(22, false)]),
            HostEvent::Backspace => evs.push(Event::Backspace),
            HostEvent::Enter if playing => out.extend([Input::Key(36, true), Input::Key(36, false)]),
            HostEvent::Enter => evs.push(Event::Enter),
            HostEvent::Key { code, down, ch } if playing => match (keys::from_android(code), ch) {
                (Some(k), _) => out.push(Input::Key(k, down)),
                (None, Some(c)) if down => out.push(Input::Char(c)),
                _ => {}
            },
            HostEvent::Key { code, down: true, ch } => match (code, ch) {
                (67, _) => evs.push(Event::Backspace),
                (66 | 160, _) => evs.push(Event::Enter),
                (_, Some(c)) => evs.push(Event::Text(c.into())),
                _ => {}
            },
            HostEvent::Key { .. } => {}
            HostEvent::Back => self.go_back(ui, s),
            HostEvent::MouseAt(x, y) if playing && !covered => {
                let v = self.mouse.view;
                let (gw, gh) = self.mouse.guest;
                out.push(Input::Move(((x - v.x) / v.w * gw as f32) as i32, ((y - v.y) / v.h * gh as f32) as i32));
            }
            HostEvent::MouseBy(x, y) if playing => out.push(Input::MoveBy(x as i32, y as i32)),
            HostEvent::MouseButton(b, d) if playing && !covered => out.push(Input::Button(b, d)),
            HostEvent::Wheel(d) if playing => {
                let b = if d > 0.0 { 4 } else { 5 };
                (0..(d.abs().ceil() as i32).min(10)).for_each(|_| out.extend([Input::Button(b, true), Input::Button(b, false)]));
            }
            HostEvent::Wheel(d) => {
                let (w, h) = ui.size();
                evs.push(Event::Wheel(w / 2.0, h / 2.0, d));
            }
            HostEvent::MouseAt(..) | HostEvent::MouseBy(..) | HostEvent::MouseButton(..) => {}
            HostEvent::Pad { slot, name, pad } => {
                if let Some(p) = s.and_then(|s| s.pads.as_ref()) {
                    p.connect(slot, name);
                    p.update(slot, pad);
                }
            }
            HostEvent::Picked { pick, name, file } => {
                let r = match pick {
                    Pick::Program => self.svc.import_file(file, &name, &self.add_env),
                    Pick::Backup => self.svc.restore_env(file),
                    Pick::Component => self.svc.import_component(file, &name),
                    Pick::Icon(id) => {
                        self.icons.remove(&id);
                        self.svc.set_icon(&id, file)
                    }
                };
                self.check(ui, r);
            }
            HostEvent::Clipboard(t) => {
                if let Some(s) = s {
                    s.x.input(Input::Clipboard(t));
                }
            }
            HostEvent::Dark(d) => self.dark = d,
            HostEvent::Insets(i) => self.insets = i,
            HostEvent::KeyboardHeight(h) => {
                self.kb = h;
                if h == 0.0 {
                    self.typing = false;
                }
            }
            HostEvent::Pause => {
                out.push(Input::ReleaseAll);
                self.pads.release(out);
                self.mouse.cancel(out);
                (self.first, self.sticky) = (None, vec![]);
                if let Some(s) = s {
                    s.suspend(true);
                }
            }
            HostEvent::Resume => {
                if let Some(s) = s {
                    s.suspend(false);
                }
            }
            HostEvent::Launch(id) => {
                if s.is_none() {
                    self.launch(ui, &id);
                }
            }
        }
    }
    fn go_back(&mut self, ui: &mut Ui, s: Option<&Session>) {
        if ui.close_popup() {
        } else if s.is_some() {
            if self.tasks {
                self.tasks = false
            } else {
                self.bar = !self.bar
            }
        } else if self.dialog.take().is_some() || self.draft.take().is_some() {
        } else if self.page == Page::Home && !self.find.is_empty() {
            self.find.clear();
        } else if self.page == Page::Settings && self.settings_open && !self.split_settings(ui) {
            self.settings_open = false;
        } else if let Some(p) = self.back.pop() {
            self.page = p;
        } else if self.page != Page::Home {
            self.page = Page::Home;
        } else {
            self.cmds.push(HostCmd::Leave);
        }
        ui.blur();
    }

    // ---- main window -----------------------------------------------------
    fn main_view(&mut self, ui: &mut Ui) {
        let (w, h) = ui.size();
        let [it, ir, ib, il] = self.insets;
        ui.cv.backdrop(ui.th.bg_top, ui.th.bg, 0.5);
        let job = self.svc.take_job();
        if let Some(j) = job {
            self.job_done(ui, j);
        }
        let running = self.snap.job.as_ref().is_some_and(|j| !j.done);
        if running || self.dialog.is_some() {
            ui.enabled = false;
        }
        let iw = w - il - ir;
        let phone = iw < 600.0;
        let bar = r(0.0, h - TASKBAR - ib, w, TASKBAR + ib);
        let area = if phone {
            ui.bottom = bar.h;
            // The page continues below the translucent taskbar, which gets its taps first.
            ui.set_mask(Some(bar));
            r(il, it, iw, h - it)
        } else {
            let nw = if iw >= 900.0 { 232.0 } else { 74.0 };
            ui.bottom = ib + 12.0;
            self.side_nav(ui, r(0.0, 0.0, nw + il, h));
            r(nw + il, it, iw - nw, h - it)
        };
        // The soft keyboard covers the bottom; content stays scrollable above it.
        let area = r(area.x, area.y, area.w, area.h.min(h - it - self.kb).max(80.0));
        let y = ui.begin_scroll("page", area);
        let pad = if area.w < 600.0 { 16.0 } else { 28.0 };
        let cw = (area.w - pad * 2.0).min(1080.0);
        // A new page rises into place.
        let key = format!("enter {:?} {}", self.page, self.page == Page::Settings && self.settings_open);
        let rise = (1.0 - ui.ease_from(&key, 0.0, 1.0)) * 18.0;
        let (x, top) = (area.x + pad, y + pad + rise);
        let end = match self.page.clone() {
            Page::Home => self.home(ui, x, top, cw),
            Page::Apps => self.apps(ui, x, top, cw),
            Page::Add => self.add(ui, x, top, cw),
            Page::Runtime => self.runtime(ui, x, top, cw),
            Page::Files => self.files(ui, x, top, cw),
            Page::Settings => self.settings(ui, x, top, cw),
            Page::Diagnostics => self.diagnostics(ui, x, top, cw),
            Page::App(id) => self.app_page(ui, x, top, cw, &id),
        };
        ui.end_scroll("page", area, end - rise + pad + if phone { bar.h } else { ib });
        ui.set_mask(None);
        if phone {
            self.taskbar(ui, bar);
        }
        if running {
            self.job_dialog(ui);
        } else if let Some(d) = self.dialog.take() {
            self.show_dialog(ui, d);
        }
    }
    fn side_nav(&mut self, ui: &mut Ui, a: R) {
        let t = ui.th;
        let wide = a.w > 150.0;
        let x = self.insets[3] + 12.0;
        let mut y = self.insets[0] + 8.0;
        // Short landscape screens have no room for the name and get tighter rows, so every section stays reachable.
        if a.h - self.insets[2] - y > 370.0 {
            y += 12.0;
            logo(ui, r(x + 7.0, y, 36.0, 36.0));
            if wide {
                ui.label("WinOS", x + 56.0, y + 17.0, T_HEAD, Semibold, t.text);
                ui.label("Windows apps", x + 56.0, y + 33.0, T_CAP, Regular, t.text2);
            }
            y += 56.0;
        }
        let step = ((a.h - self.insets[2] - y - 8.0) / NAV.len() as f32).min(44.0);
        let ih = step - 4.0;
        for (p, icon, name) in NAV {
            if p == Page::Settings {
                y = y.max(a.h - self.insets[2] - step * 2.0 - 12.0);
            }
            let ir = r(x, y, a.w - self.insets[3] - 24.0, ih);
            let on = self.page == p || (p == Page::Apps && matches!(self.page, Page::App(_)));
            if ui.tap(ir) {
                self.go(p);
            }
            if on || ui.held(ir) {
                ui.fill(ir, R_CTRL, if on { t.text.a(if t.dark { 24 } else { 16 }) } else { t.hover });
            }
            let v = ui.ease(name, on as u8 as f32);
            ui.fill(r(ir.x, ir.y + ih / 2.0 - 9.0 * v, 3.0, 18.0 * v), 1.5, t.accent);
            ui.icon(icon, on, ir.x + 14.0, ir.y + ih / 2.0 - I_M / 2.0, I_M, if on { t.accent } else { t.text });
            if wide {
                ui.label(name, ir.x + 50.0, ir.y + ih / 2.0 + 5.0, T_BODY, if on { Semibold } else { Regular }, t.text);
            }
            y += step;
        }
    }
    /// Translucent bar with centred buttons at the bottom of a phone screen.
    fn taskbar(&mut self, ui: &mut Ui, a: R) {
        let t = ui.th;
        ui.glass_fill(a, 0.0);
        ui.fill(r(a.x, a.y, a.w, 1.0), 0.0, t.border);
        let items = [
            (Some(Page::Home), "home", "Home"),
            (Some(Page::Apps), "apps", "Apps"),
            (Some(Page::Add), "add", "Add"),
            (Some(Page::Files), "folder", "Files"),
            (None, "menu", "More"),
        ];
        let bw = (a.w / items.len() as f32).min(86.0);
        let left = a.x + (a.w - bw * items.len() as f32) / 2.0;
        for (i, (p, icon, name)) in items.into_iter().enumerate() {
            let ir = r(left + i as f32 * bw, a.y, bw, TASKBAR);
            let on = match &p {
                Some(Page::Apps) => matches!(self.page, Page::Apps | Page::App(_)),
                Some(p) => *p == self.page,
                None => matches!(self.page, Page::Runtime | Page::Settings | Page::Diagnostics),
            };
            let hit = ui.tap(ir);
            let v = ui.ease(name, on as u8 as f32);
            let b = r(ir.x + 5.0, ir.y + 5.0, bw - 10.0, TASKBAR - 10.0);
            if on || ui.held(ir) {
                ui.fill(b, RADIUS, if t.dark { Color(255, 255, 255, 22) } else { Color(255, 255, 255, 170) });
                ui.stroke(b, RADIUS, t.border);
            }
            ui.icon(icon, on, ir.x + bw / 2.0 - I_M / 2.0, ir.y + 10.0, I_M, if on { t.accent } else { t.text });
            ui.label_center(name, r(ir.x, ir.y + 34.0, bw, 14.0), T_CAP, if on { Semibold } else { Regular }, if on { t.text } else { t.text2 });
            let pw = 6.0 + 12.0 * v;
            if v > 0.0 {
                ui.fill(r(ir.x + (bw - pw) / 2.0, b.bottom() - 3.0, pw, 3.0), 1.5, t.accent.a((255.0 * v) as u8));
            }
            if hit {
                match p {
                    Some(p) => self.go(p),
                    None => self.dialog = Some(Dialog::More),
                }
            }
        }
    }

    // ---- jobs and dialogs ------------------------------------------------
    fn job_done(&mut self, ui: &mut Ui, j: winos_runtime::service::Job) {
        if let Some(e) = j.error {
            self.dialog = Some(Dialog::Message { title: j.title, body: e });
            return;
        }
        match j.outcome {
            Outcome::Draft(d) => {
                self.draft = Some(*d);
                self.go(Page::Add);
                ui.scroll_top("page");
            }
            Outcome::Installed(l, env) => self.dialog = Some(Dialog::Installed { list: l.into_iter().map(|(a, b, c)| (a, b, c, true)).collect(), env }),
            Outcome::File(f) => {
                ui.toast(format!("Saved {}", f.file_name().unwrap_or_default().to_string_lossy()), true);
                self.cmds.push(HostCmd::SaveFile(f));
            }
            Outcome::None => ui.toast(format!("{}: done", j.title), true),
        }
    }
    fn job_dialog(&mut self, ui: &mut Ui) {
        let Some(j) = self.snap.job.clone() else { return };
        let (a, foot) = ui.dialog(&j.title, None, 440.0, 66.0);
        let t = ui.th;
        ui.spinner(a.x + 12.0, a.y + 14.0, 9.0);
        let pct = format!("{}%", (j.progress * 100.0) as i32);
        let pw = ui.width(&pct, T_BODY, Semibold);
        ui.label(&pct, a.right() - pw, a.y + 19.0, T_BODY, Semibold, t.text);
        ui.label_fit(&j.detail, a.x + 36.0, a.y + 19.0, T_BODY, Regular, t.text2, a.w - 48.0 - pw);
        ui.progress(r(a.x, a.y + 44.0, a.w, 4.0), j.progress);
        if ui.dialog_buttons(foot, &[("Cancel", Kind::Secondary, true)]).is_some() {
            self.svc.cancel_job();
        }
    }
    fn show_dialog(&mut self, ui: &mut Ui, d: Dialog) {
        let t = ui.th;
        // The confirming button comes first: `(confirmed, cancelled)`.
        let buttons = |ui: &mut Ui, foot: R, yes: &str, kind: Kind, on: bool| {
            let i = ui.dialog_buttons(foot, &[(yes, kind, on), ("Cancel", Kind::Secondary, true)]);
            (i == Some(0), i == Some(1))
        };
        let text_w = |ui: &Ui| 420.0f32.min(ui.size().0 - 72.0) - 6.0;
        match d {
            Dialog::Message { title, body } => {
                let bh = ui.para_height(&body, text_w(ui), T_BODY);
                let (a, foot) = ui.dialog(&title, Some(("error", t.bad)), 468.0, bh);
                ui.dialog_text(a, &body);
                if ui.dialog_buttons(foot, &[("OK", Kind::Primary, true)]).is_none() {
                    self.dialog = Some(Dialog::Message { title, body });
                }
            }
            Dialog::Confirm { title, body, yes, act } => {
                let bh = ui.para_height(&body, text_w(ui), T_BODY);
                let (a, foot) = ui.dialog(&title, Some(("warning", t.warn)), 468.0, bh);
                ui.dialog_text(a, &body);
                match buttons(ui, foot, &yes, Kind::Danger, true) {
                    (true, _) => self.act(ui, act),
                    (_, true) => {}
                    _ => self.dialog = Some(Dialog::Confirm { title, body, yes, act }),
                }
            }
            Dialog::NewEnv(mut name) => {
                let text = "A separate drive C: and registry for programs that should not affect each other. Uses about 320 MB.";
                let th = ui.para_height(text, text_w(ui), T_BODY);
                let (a, foot) = ui.dialog("New environment", None, 468.0, th + 56.0);
                ui.para(text, a.x, a.y, a.w, T_BODY, t.text2);
                ui.text_field("newenv", r(a.x, a.y + th + 14.0, a.w, 42.0), &mut name, "Name");
                match buttons(ui, foot, "Create", Kind::Primary, !name.trim().is_empty()) {
                    (true, _) => {
                        let r = self.svc.create_env(&name);
                        self.check(ui, r);
                    }
                    (_, true) => {}
                    _ => self.dialog = Some(Dialog::NewEnv(name)),
                }
            }
            Dialog::Rename { id, mut name } => {
                let (a, foot) = ui.dialog("Rename", None, 440.0, 44.0);
                ui.text_field("rename", r(a.x, a.y, a.w, 42.0), &mut name, "Name");
                match buttons(ui, foot, "Save", Kind::Primary, !name.trim().is_empty()) {
                    (true, _) => self.svc.update(|s| {
                        if let Some(a) = s.app_mut(&id) {
                            a.name = name.trim().into();
                        }
                    }),
                    (_, true) => {}
                    _ => self.dialog = Some(Dialog::Rename { id, name }),
                }
            }
            Dialog::Pair { dll, app, mut name, mut value } => {
                let (a, foot) = ui.dialog(if dll { "DLL override" } else { "Environment variable" }, None, 440.0, 96.0);
                ui.text_field("pair-n", r(a.x, a.y, a.w, 42.0), &mut name, if dll { "DLL name, for example d3d9" } else { "Name" });
                const ORDER: [(&str, &str); 4] =
                    [("Native, then built-in", "native,builtin"), ("Built-in, then native", "builtin,native"), ("Built-in only", "builtin"), ("Disabled", "disabled")];
                let field = r(a.x, a.y + 54.0, a.w, 42.0);
                if dll {
                    let sel = ORDER.iter().position(|o| o.1 == value).unwrap_or(0);
                    if let Some(i) = ui.dropdown("pair-v", field, &ORDER.map(|o| o.0), sel) {
                        value = ORDER[i].1.into();
                    }
                    if value.is_empty() {
                        value = ORDER[0].1.into();
                    }
                } else {
                    ui.text_field("pair-v", field, &mut value, "Value");
                }
                let clean = name.trim().trim_end_matches(".dll").to_string();
                let ok = if dll { !clean.is_empty() && clean.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b)) } else { valid_env_name(&clean) };
                match buttons(ui, foot, "Save", Kind::Primary, ok) {
                    (true, _) => self.svc.update(|s| {
                        let c = match &app {
                            Some(id) => s.app_mut(id).and_then(|a| a.config.as_mut()),
                            None => Some(&mut s.settings.run),
                        };
                        if let Some(c) = c {
                            if dll { &mut c.dll_overrides } else { &mut c.env }.insert(clean, value);
                        }
                    }),
                    (_, true) => {}
                    _ => self.dialog = Some(Dialog::Pair { dll, app, name, value }),
                }
            }
            Dialog::Installed { mut list, env } => {
                let n = list.len().min(6) as f32;
                let text = "The installer added these programs. Choose which ones to show in your library.";
                let th = ui.para_height(text, text_w(ui), T_BODY) + 10.0;
                let (a, foot) = ui.dialog("Add installed programs", None, 468.0, n * 54.0 + th);
                ui.para(text, a.x, a.y, a.w, T_BODY, t.text2);
                let area = r(a.x, a.y + th, a.w, a.h - th);
                let mut y = ui.begin_scroll("installed", area);
                for l in &mut list {
                    ui.label_fit(&l.0, a.x + 2.0, y + 22.0, T_BODY, Semibold, t.text, a.w - 64.0);
                    ui.label_fit(&l.1, a.x + 2.0, y + 40.0, T_SMALL, Regular, t.text2, a.w - 64.0);
                    ui.toggle(&l.1, a.right() - 50.0, y + 27.0, l.3);
                    if ui.tap(r(a.x, y, a.w, 54.0)) {
                        l.3 = !l.3;
                    }
                    y += 54.0;
                }
                ui.end_scroll("installed", area, y);
                match buttons(ui, foot, "Add", Kind::Primary, list.iter().any(|l| l.3)) {
                    (true, _) => {
                        for l in list.iter().filter(|l| l.3) {
                            let r = self.svc.add_installed(&l.0, &l.1, &l.2, &env);
                            self.check(ui, r);
                        }
                        self.go(Page::Apps);
                    }
                    (_, true) => {}
                    _ => self.dialog = Some(Dialog::Installed { list, env }),
                }
            }
            Dialog::More => self.more_panel(ui),
        }
    }
    /// Panel above the taskbar with the sections that have no button there.
    fn more_panel(&mut self, ui: &mut Ui) {
        let (sw, sh) = ui.size();
        let t = ui.th;
        ui.enabled = true;
        let v = ui.ease_from("more", 0.0, 1.0);
        let w = (sw - 24.0).min(400.0);
        let a = r(sw - 12.0 - w, sh - ui.bottom - 152.0 + (1.0 - v) * 30.0, w, 140.0);
        ui.glass_panel(a, R_OVER, true);
        let gap = 10.0;
        let bw = (w - 32.0 - gap * 2.0) / 3.0;
        let about = [("Wine and tools", 2), ("App options", 6), ("Check this phone", 4)];
        for (i, ((p, icon, name), (sub, color))) in [NAV[3].clone(), NAV[5].clone(), NAV[6].clone()].into_iter().zip(about).enumerate() {
            let c = r(a.x + 16.0 + i as f32 * (bw + gap), a.y + 16.0, bw, 108.0);
            let hit = ui.tap(c);
            ui.fill(c, RADIUS, t.card);
            ui.stroke(c, RADIUS, t.border);
            if ui.held(c) {
                ui.fill(c, RADIUS, t.hover);
            }
            ui.tile(icon, color, r(c.x + (bw - 38.0) / 2.0, c.y + 13.0, 38.0, 38.0));
            ui.label_center(name, r(c.x + 4.0, c.y + 58.0, bw - 8.0, 18.0), T_BODY - 0.5, Semibold, t.text);
            ui.label_center(sub, r(c.x + 4.0, c.y + 78.0, bw - 8.0, 14.0), T_CAP - 0.5, Regular, t.text2);
            if hit {
                self.go(p);
                return;
            }
        }
        // A tap beside the panel closes it.
        if !ui.tap(r(0.0, 0.0, sw, sh)) {
            self.dialog = Some(Dialog::More);
        }
    }
    fn act(&mut self, ui: &mut Ui, a: Act) {
        let r = match a {
            Act::RemoveApp(id) => {
                self.svc.remove_app(&id);
                self.icons.remove(&id);
                self.back.retain(|p| *p != Page::App(id.clone()));
                self.page = Page::Apps;
                Ok(())
            }
            Act::DeleteEnv(id) => self.svc.delete_env(&id),
            Act::ResetEnv(id) => self.svc.reset_env(&id),
            Act::DeleteFile(p) => self.svc.delete_file(&p),
            Act::Reinstall => self.svc.install_runtime(),
        };
        self.check(ui, r);
    }

    // ---- running app -----------------------------------------------------
    fn handle(&self, w: f32) -> R {
        r(w / 2.0 - 34.0, 0.0, 68.0, 26.0 + self.insets[0])
    }
    fn keys_y(&self, h: f32) -> f32 {
        h - self.kb - 46.0
    }
    fn finish_session(&mut self, ui: &mut Ui) {
        let Some(s) = self.svc.session() else { return };
        self.svc.clear_session();
        self.snap = self.svc.snapshot();
        self.cmds.extend([HostCmd::Landscape(false), HostCmd::Foreground(None), HostCmd::Keyboard(false)]);
        if std::mem::take(&mut self.awake) {
            self.cmds.push(HostCmd::KeepAwake(false));
        }
        self.first = None;
        if !s.ok() && !self.ending {
            let log = s.log_tail();
            let lines = winos_runtime::diagnose::relevant(&log);
            let detail = lines[lines.len().saturating_sub(4)..].join("\n");
            let reason = s.failure.lock().unwrap().clone().unwrap_or_else(|| "It closed before showing a window.".into());
            self.dialog =
                Some(Dialog::Message { title: format!("{} did not start", s.launch.title), body: format!("{reason}{}{detail}", if detail.is_empty() { "" } else { "\n\n" }) });
        }
        ui.busy = true;
    }
    fn session_view(&mut self, ui: &mut Ui, s: &Arc<Session>, out: &mut Vec<Input>) {
        let (w, h) = ui.size();
        let (gw, gh) = (s.launch.config.width as f32, s.launch.config.height as f32);
        let room = if self.typing { r(0.0, 0.0, w, (self.keys_y(h)).max(60.0)) } else { r(0.0, 0.0, w, h) };
        let k = (room.w / gw).min(room.h / gh);
        self.mouse.view = r((room.w - gw * k) / 2.0, (room.h - gh * k) / 2.0, gw * k, gh * k);
        self.mouse.guest = (gw as i32, gh as i32);
        if s.phase() != Phase::Running {
            self.starting_view(ui, s);
            return;
        }
        // Transparent: the guest picture lies below this surface.
        ui.cv.clear(Color(0, 0, 0, 0));
        ui.enabled &= !self.tasks;
        self.pads.draw(ui);
        let hd = self.handle(w);
        if !self.bar {
            let y = self.insets[0];
            ui.fill(r(w / 2.0 - 24.0, y + 5.0, 48.0, 14.0), 7.0, Color(16, 20, 28, 150));
            ui.fill(r(w / 2.0 - 11.0, y + 11.0, 22.0, 2.5), 1.2, Color(255, 255, 255, 200));
            if ui.tap(hd) {
                self.bar = true;
            }
        } else {
            self.session_bar(ui, s, out);
        }
        if self.typing {
            play::key_row(ui, self.keys_y(h), &mut self.sticky, out);
        }
        if self.tasks {
            self.task_view(ui, s);
        }
    }
    fn starting_view(&mut self, ui: &mut Ui, s: &Arc<Session>) {
        let (w, h) = ui.size();
        let t = ui.th;
        ui.cv.backdrop(t.bg_top, t.bg, 0.8);
        let (cx, cy) = (w / 2.0, h / 2.0 - 30.0);
        let id = s.launch.app_id.clone().unwrap_or_default();
        ui.cv.shadow(r(cx - 38.0, cy - 100.0, 76.0, 76.0).scaled(ui.s), 14.0 * ui.s, 24.0 * ui.s, 8.0 * ui.s, Color(0, 0, 0, 60));
        self.app_icon(ui, &id, &s.launch.title, r(cx - 38.0, cy - 100.0, 76.0, 76.0));
        let closing = s.phase() == Phase::Closing;
        ui.label_center(&s.launch.title, r(16.0, cy - 8.0, w - 32.0, 26.0), 20.0, Semibold, t.text);
        let secs = s.started.elapsed().as_secs();
        let msg = if closing {
            "Closing and saving…".to_string()
        } else if secs < 12 {
            "Starting Windows…".into()
        } else {
            format!("Still starting ({secs} s). The first start takes longer")
        };
        ui.label_center(&msg, r(16.0, cy + 22.0, w - 32.0, 22.0), T_BODY, Regular, t.text2);
        ui.spinner(cx, cy + 72.0, 15.0);
        if !closing && ui.button(r(cx - 60.0, cy + 110.0, 120.0, H_CTRL), "", "Cancel", Kind::Secondary) {
            self.ending = true;
            s.close();
        }
    }
    fn session_bar(&mut self, ui: &mut Ui, s: &Arc<Session>, out: &mut Vec<Input>) {
        let (w, h) = ui.size();
        let t = ui.th;
        let items: [(&str, &str, bool); 6] = [
            ("keyboard", "Keyboard", self.typing),
            ("cursor", if self.mouse.mode == PointerMode::Direct { "Touch" } else { "Trackpad" }, false),
            (
                "pad",
                match self.pads.kind {
                    Controls::Off => "Controls off",
                    Controls::Gamepad => "Gamepad",
                    Controls::Keyboard => "Keys",
                },
                self.pads.kind != Controls::Off,
            ),
            ("window", "Windows", false),
            ("back", "Resume", false),
            ("close", "Close app", false),
        ];
        let bw = ((w - 24.0) / items.len() as f32).min(108.0);
        let a = r((w - bw * 6.0) / 2.0 - 8.0, self.insets[0] + 8.0, bw * 6.0 + 16.0, 72.0);
        ui.cv.shadow(a.scaled(ui.s), R_OVER * ui.s, 16.0 * ui.s, 4.0 * ui.s, Color(0, 0, 0, 100));
        // The program's picture lies on another surface, so this bar is translucent without blur.
        ui.fill(a, R_OVER, t.popup.a(238));
        ui.stroke(a, R_OVER, t.border);
        for (i, (icon, name, on)) in items.into_iter().enumerate() {
            let b = r(a.x + 8.0 + i as f32 * bw, a.y + 5.0, bw, 62.0);
            let hit = ui.tap(b);
            if on || ui.held(b) {
                ui.fill(b.inset(2.0), R_CTRL, t.hover);
            }
            if on {
                ui.fill(r(b.x + bw / 2.0 - 9.0, b.bottom() - 6.0, 18.0, 3.0), 1.5, t.accent);
            }
            let c = if i == 5 {
                t.bad
            } else if on {
                t.accent
            } else {
                t.text
            };
            ui.icon(icon, on, b.x + bw / 2.0 - I_M / 2.0, b.y + 9.0, I_M, c);
            ui.label_center(name, r(b.x, b.y + 36.0, bw, 16.0), T_CAP, Regular, c);
            if !hit {
                continue;
            }
            match i {
                0 => {
                    self.typing = !self.typing;
                    self.cmds.push(HostCmd::Keyboard(self.typing));
                    self.bar = false;
                }
                1 => self.mouse.mode = if self.mouse.mode == PointerMode::Direct { PointerMode::Trackpad } else { PointerMode::Direct },
                2 => {
                    let next = match self.pads.kind {
                        Controls::Off => Controls::Gamepad,
                        Controls::Gamepad => Controls::Keyboard,
                        Controls::Keyboard => Controls::Off,
                    };
                    self.pads.set_kind(next, out);
                }
                3 => (self.tasks, self.bar) = (true, false),
                4 => self.bar = false,
                _ => {
                    self.ending = true;
                    s.close();
                }
            }
        }
        if ui.tap(r(0.0, 0.0, w, h)) {
            self.bar = false;
        }
    }
    fn task_view(&mut self, ui: &mut Ui, s: &Arc<Session>) {
        let windows = s.x.windows();
        let mut procs = s.processes();
        procs.retain(|p| p.name.to_lowercase().ends_with(".exe"));
        ui.busy = true;
        let t = ui.th;
        let (area, foot) = ui.dialog("Windows and tasks", None, 560.0, 360.0);
        let a = area;
        let mut y = ui.begin_scroll("tasks", area);
        ui.label("Open windows", a.x, y + 16.0, T_SMALL, Semibold, t.text2);
        y += 26.0;
        for win in &windows {
            let row = r(a.x, y, a.w - 8.0, 46.0);
            let close = ui.icon_button(r(row.right() - 42.0, y + 5.0, 38.0, 36.0), "close", false, t.text2);
            if ui.held(row) {
                ui.fill(row, R_CTRL, t.hover);
            }
            ui.icon("window", win.focused, a.x + 6.0, y + 12.0, 22.0, if win.focused { t.accent } else { t.text2 });
            let title = if win.title.is_empty() { &win.class } else { &win.title };
            ui.label_fit(title, a.x + 40.0, y + 28.0, T_BODY, if win.focused { Semibold } else { Regular }, t.text, row.w - 90.0);
            if close {
                s.x.input(Input::CloseWindow(win.id));
            } else if ui.tap(row) {
                s.x.input(Input::ActivateWindow(win.id));
                self.tasks = false;
            }
            y += 48.0;
        }
        ui.label("Processes", a.x, y + 22.0, T_SMALL, Semibold, t.text2);
        y += 32.0;
        for p in &procs {
            ui.label_fit(&p.name, a.x + 6.0, y + 22.0, T_BODY, Regular, t.text, a.w - 180.0);
            let mem = format!("{} MB", p.memory_kb / 1024);
            let mw = ui.width(&mem, T_SMALL, Regular);
            ui.label(&mem, a.right() - 104.0 - mw, y + 22.0, T_SMALL, Regular, t.text2);
            if ui.button(r(a.right() - 88.0, y + 1.0, 76.0, 32.0), "", "End", Kind::Secondary) {
                winos_runtime::process::kill(&self.svc.paths.rootfs(), p.pid);
            }
            y += 38.0;
        }
        ui.end_scroll("tasks", area, y);
        if ui.dialog_buttons(foot, &[("Close", Kind::Secondary, true)]).is_some() {
            self.tasks = false;
        }
        let kb = s.audio.bytes.load(Ordering::Relaxed) / 1024;
        ui.label_fit(&format!("Sound: {kb} KB played"), foot.x, foot.y + 24.0, T_SMALL, Regular, t.text2, foot.w / 2.0 - 12.0);
    }
}

/// The WinOS mark: two offset window panes with a play notch.
pub(crate) fn logo(ui: &mut Ui, a: R) {
    let k = a.w / 36.0;
    let s = ui.s;
    ui.cv.gradient(a.scaled(s), 9.0 * k * s, BRAND[0], BRAND[1]);
    mark(ui, a);
}
const BRAND: [Color; 2] = [rgb(0x1fb0c4), rgb(0x0b4d9c)];
fn mark(ui: &mut Ui, a: R) {
    let k = a.w / 36.0;
    let back = r(a.x + 7.5 * k, a.y + 8.0 * k, 16.0 * k, 13.0 * k).scaled(ui.s);
    ui.cv.stroke(back, 3.0 * k * ui.s, 1.6 * k * ui.s, Color(255, 255, 255, 190));
    ui.fill(r(a.x + 12.5 * k, a.y + 14.0 * k, 16.5 * k, 14.0 * k), 3.0 * k, rgb(0xffffff));
    ui.icon("play", true, a.x + 15.6 * k, a.y + 15.8 * k, 10.6 * k, rgb(0x0b5cad));
}
/// Launcher artwork as straight-alpha RGBA: `background`, `foreground`, `status` or the full tile.
pub fn brand_image(kind: &str, size: i32) -> Vec<u8> {
    let n = size as f32;
    let mut ui = Ui::new(size, size, 1.0);
    let all = r(0.0, 0.0, n, n);
    match kind {
        "background" => ui.cv.gradient(all, 0.0, BRAND[0], BRAND[1]),
        // Launchers crop adaptive icons to the middle two thirds.
        "foreground" => mark(&mut ui, all.inset(n * 0.2)),
        "status" => ui.icon("window", true, n * 0.08, n * 0.08, n * 0.84, rgb(0xffffff)),
        _ => logo(&mut ui, all),
    }
    ui.cv
        .px
        .iter()
        .flat_map(|p| {
            let f = |v: u8| if p[3] == 0 { 0 } else { (v as u32 * 255 / p[3] as u32).min(255) as u8 };
            [f(p[0]), f(p[1]), f(p[2]), p[3]]
        })
        .collect()
}
pub(crate) fn letter_icon(ui: &mut Ui, name: &str, a: R) {
    ui.cv.gradient(a.scaled(ui.s), a.w * 0.2 * ui.s, TILES[(id(name) % 8) as usize][0], TILES[(id(name) % 8) as usize][1]);
    let l: String = name.chars().find(|c| c.is_alphanumeric()).unwrap_or('?').to_uppercase().collect();
    ui.label_center(&l, a, a.w * 0.46, Semibold, rgb(0xffffff));
}
