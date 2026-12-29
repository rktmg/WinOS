//! Application state, navigation, dialogs and the running-app view.
use crate::canvas::*;
use crate::personalize::Do;
use crate::play::{self, Controls, Mouse, Pads, Phase as TouchPhase, Touch};
use crate::text::Weight::{Regular, Semibold};
use crate::ui::*;
use crate::windows::{scroll_key, Win};
use std::collections::HashMap;
use std::fs::File;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};
use winos_runtime::core::model::*;
use winos_runtime::gamepad::Pad;
use winos_runtime::reset::{Part, Plan};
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
        /// The taskbar behind the navigation buttons is dark.
        dark: bool,
        /// The status bar lies on something dark.
        top: bool,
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
/// The window a page belongs to.
pub(crate) fn group(p: &Page) -> &Page {
    if matches!(p, Page::App(_)) {
        &Page::Apps
    } else {
        p
    }
}
/// Key of a section in the lists of shortcuts and taskbar buttons.
pub(crate) fn page_key(p: &Page) -> &'static str {
    match p {
        Page::Home => "home",
        Page::Apps | Page::App(_) => "apps",
        Page::Add => "add",
        Page::Runtime => "runtime",
        Page::Files => "files",
        Page::Settings => "settings",
        Page::Diagnostics => "diagnostics",
    }
}
/// Page, icon and name of a section.
pub(crate) fn section(key: &str) -> Option<(Page, &'static str, &'static str)> {
    NAV.iter().find(|n| n.0 != Page::Home && page_key(&n.0) == key).cloned()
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
    /// The second value keeps personal files.
    ResetEnv(String, bool),
    DeleteFile(PathBuf),
    Reinstall,
    /// Defaults for the whole desktop, or only for its icons.
    RestoreDesktop(bool),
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
    /// Asks how to reset an environment and shows what goes and what stays.
    Reset {
        id: String,
        name: String,
        /// Filled in by a thread, because counting files can take a moment.
        plan: Arc<OnceLock<Plan>>,
        erase: bool,
        sure: bool,
    },
    /// Start menu.
    Start,
    /// Panel of the clock: state of Windows support and what happened recently.
    Activity,
    Rename {
        id: String,
        name: String,
    },
    /// Changes the name below an icon, not that of the program.
    RenameShortcut {
        key: String,
        name: String,
    },
    Properties {
        title: String,
        body: String,
        /// Program whose details can be opened.
        app: Option<String>,
    },
}
pub struct App {
    pub(crate) svc: Arc<Service>,
    /// App id (empty for a Wine tool) whose start is being prepared in the background.
    launching: Option<String>,
    /// What the Diagnostics page shows from disk, kept until the state changes.
    pub(crate) diag: Option<crate::screens::DiagCache>,
    /// Custom screen size as typed, while the user edits it.
    pub(crate) size_draft: Option<(String, String)>,
    /// The user picked Custom, so the size is kept even while it matches a preset.
    pub(crate) size_custom: bool,
    pub(crate) snap: Snapshot,
    pub(crate) rev: u64,
    ui: Option<Ui>,
    pub(crate) page: Page,
    pub(crate) back: Vec<Page>,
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
    pub(crate) insets: [f32; 4],
    pub(crate) kb: f32,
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
    bars: Option<(bool, bool)>,
    // Desktop
    pub(crate) wall: Option<(i32, i32, bool, Vec<[u8; 4]>)>,
    /// Open windows, the front one last.
    pub(crate) wins: Vec<Win>,
    /// The next window opens maximized, like the last one that was changed.
    pub(crate) full: bool,
    /// The display shows one window at a time.
    pub(crate) single: bool,
    /// Size of the page area of the window that is being drawn.
    pub(crate) view: (f32, f32),
    /// Shortcut below a resting finger. Moving the finger moves the shortcut.
    pub(crate) lift: Option<String>,
    /// Entries of the open context menu.
    pub(crate) menu: Vec<Do>,
    /// Tab of the desktop settings.
    pub(crate) desk_tab: usize,
    /// Missing system files, with the state and time they were counted at.
    missing: std::cell::Cell<Option<(u64, f32, usize)>>,
    pub(crate) minute: i64,
    /// The open window in the last frame.
    #[cfg(test)]
    pub(crate) win: Option<R>,
    #[cfg(test)]
    pub(crate) rects: Vec<(Page, R)>,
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
            launching: None,
            diag: None,
            size_draft: None,
            size_custom: false,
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
            wall: None,
            wins: vec![],
            full: false,
            single: false,
            view: (0.0, 0.0),
            lift: None,
            menu: vec![],
            desk_tab: 0,
            missing: Default::default(),
            minute: 0,
            #[cfg(test)]
            win: None,
            #[cfg(test)]
            rects: vec![],
            captured: false,
        }
    }
    /// Missing system files. Looking for them on the disk in every frame would be wasteful.
    pub(crate) fn svc_missing(&self) -> usize {
        match self.missing.get() {
            Some((rev, at, n)) if rev == self.rev && self.clock - at < 3.0 => n,
            _ => {
                let n = self.svc.verify_runtime().len();
                self.missing.set(Some((self.rev, self.clock, n)));
                n
            }
        }
    }
    pub fn resize(&mut self, w: i32, h: i32, scale: f32) {
        self.svc.set_display(w, h);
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
    #[cfg(test)]
    pub fn marks(&self) -> Vec<(String, R)> {
        self.ui.as_ref().unwrap().marks.clone()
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
            let old = std::mem::replace(&mut self.page, p);
            // The desktop is where every window ends, so Back does not need to remember it.
            if old != Page::Home {
                self.back.push(old);
            }
            self.back.truncate(20);
            let key = scroll_key(&self.page);
            self.ui.as_mut().into_iter().for_each(|u| u.scroll_top(&key));
        }
    }
    /// Whether the interface shows something new without any input.
    pub fn stale(&self) -> bool {
        self.svc.revision() != self.rev || crate::desktop::minute() != self.minute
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
            let name = self.snap.state.app(id).map(|a| a.name.clone()).unwrap_or_default();
            ui.toast(format!("Starting {name}"), true);
            self.launching = Some(id.to_string());
        }
    }
    pub(crate) fn tool(&mut self, ui: &mut Ui, title: &str, env: &str, argv: &[&str]) {
        let r = self.svc.launch_tool(title, env, argv);
        if self.check(ui, r).is_some() {
            ui.toast(format!("Starting {title}"), true);
            self.launching = Some(String::new());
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
        let top = theme.dark || !self.active().is_some_and(|w| w.max);
        if self.bars.replace((theme.dark, top)) != Some((theme.dark, top)) {
            self.cmds.push(HostCmd::Bars { dark: theme.dark, top });
        }
        let session = self.svc.session().filter(|s| s.phase() != Phase::Ended);
        // A start in the background takes the session over when it is ready, or says why it failed.
        if let Some(id) = self.launching.clone() {
            if session.is_some() {
                self.launching = None;
                self.session_started();
            } else if !self.svc.starting() {
                self.launching = None;
                let why = self.snap.state.app(&id).and_then(|a| a.last_error.clone());
                ui.toast(why.unwrap_or_else(|| "The program did not start".into()), false);
            }
        }
        let mut evs = vec![];
        let mut out = vec![];
        for e in events {
            self.host_event(&mut ui, e, session.as_deref(), &mut evs, &mut out);
        }
        ui.begin(&evs, dt);
        ui.bars = (self.insets[0], self.insets[2].max(self.kb));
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
                if h != self.kb {
                    ui.show_focus();
                }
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
        } else if self.page == Page::Settings && self.settings_open && !self.split_settings() {
            self.settings_open = false;
        } else if let Some(p) = self.back.pop() {
            if group(&p) != group(&self.page) {
                let old = self.page.clone();
                self.wins.retain(|w| group(&w.page) != group(&old));
            }
            self.page = p;
        } else if self.page != Page::Home {
            let old = self.page.clone();
            self.close(ui, &old);
        } else {
            self.cmds.push(HostCmd::Leave);
        }
        ui.blur();
    }

    // ---- jobs and dialogs ------------------------------------------------
    pub(crate) fn job_done(&mut self, ui: &mut Ui, j: winos_runtime::service::Job) {
        if let Some(e) = j.error {
            self.dialog = Some(Dialog::Message { title: j.title, body: e });
            return;
        }
        match j.outcome {
            Outcome::Draft(d) => {
                self.draft = Some(*d);
                self.go(Page::Add);
                ui.scroll_top(&scroll_key(&Page::Add));
            }
            Outcome::Installed(l, env) => self.dialog = Some(Dialog::Installed { list: l.into_iter().map(|(a, b, c)| (a, b, c, true)).collect(), env }),
            Outcome::File(f) => {
                ui.toast(format!("Saved {}", f.file_name().unwrap_or_default().to_string_lossy()), true);
                self.cmds.push(HostCmd::SaveFile(f));
            }
            Outcome::Backup(f, note) => {
                match note {
                    Some(body) => self.dialog = Some(Dialog::Message { title: "Backup is not complete".into(), body }),
                    None => ui.toast(format!("Saved {}", f.file_name().unwrap_or_default().to_string_lossy()), true),
                }
                self.cmds.push(HostCmd::SaveFile(f));
            }
            Outcome::None => ui.toast(format!("{}: done", j.title), true),
        }
    }
    pub(crate) fn job_dialog(&mut self, ui: &mut Ui) {
        let Some(j) = self.snap.job.clone() else { return };
        let (a, foot) = ui.dialog(&j.title, None, 440.0, 66.0);
        let t = ui.th;
        ui.spinner(a.x + 12.0, a.y + 14.0, 9.0);
        let pct = format!("{}%", (j.progress * 100.0) as i32);
        let pw = ui.width(&pct, T_BODY, Semibold);
        ui.label(&pct, a.right() - pw, a.y + 19.0, T_BODY, Semibold, t.text);
        ui.label_fit(&j.detail, a.x + 36.0, a.y + 19.0, T_BODY, Regular, t.text2, a.w - 48.0 - pw);
        ui.progress(r(a.x, a.y + 44.0, a.w, 4.0), j.progress);
        if ui.dialog_buttons(foot, &[("Cancel", Kind::Secondary, j.can_cancel)]).is_some() {
            self.svc.cancel_job();
        }
    }
    pub(crate) fn show_dialog(&mut self, ui: &mut Ui, d: Dialog) {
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
                form(ui, a, th + 56.0, |ui, y| {
                    ui.para(text, a.x, y, a.w, T_BODY, t.text2);
                    ui.text_field("newenv", r(a.x, y + th + 14.0, a.w, 42.0), &mut name, "Name");
                });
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
                form(ui, a, 44.0, |ui, y| _ = ui.text_field("rename", r(a.x, y, a.w, 42.0), &mut name, "Name"));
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
            Dialog::RenameShortcut { key, mut name } => {
                let (a, foot) = ui.dialog("Rename shortcut", None, 440.0, 44.0);
                form(ui, a, 44.0, |ui, y| _ = ui.text_field("rename-key", r(a.x, y, a.w, 42.0), &mut name, "Original name"));
                match buttons(ui, foot, "Save", Kind::Primary, true) {
                    (true, _) => self.desk_set(|d| d.rename(&key, &name)),
                    (_, true) => {}
                    _ => self.dialog = Some(Dialog::RenameShortcut { key, name }),
                }
            }
            Dialog::Properties { title, body, app } => {
                let bh = ui.para_height(&body, text_w(ui), T_BODY);
                let (a, foot) = ui.dialog(&title, Some(("info", t.accent)), 468.0, bh);
                ui.dialog_text(a, &body);
                let mut b = vec![("OK", Kind::Primary, true)];
                if app.is_some() {
                    b.push(("Details", Kind::Secondary, true));
                }
                match (ui.dialog_buttons(foot, &b), app) {
                    (None, app) => self.dialog = Some(Dialog::Properties { title, body, app }),
                    (Some(1), Some(id)) => self.go(Page::App(id)),
                    _ => {}
                }
            }
            Dialog::Pair { dll, app, mut name, mut value } => {
                let (a, foot) = ui.dialog(if dll { "DLL override" } else { "Environment variable" }, None, 440.0, 96.0);
                const ORDER: [(&str, &str); 4] =
                    [("Native, then built-in", "native,builtin"), ("Built-in, then native", "builtin,native"), ("Built-in only", "builtin"), ("Disabled", "disabled")];
                form(ui, a, 96.0, |ui, y| {
                    ui.text_field("pair-n", r(a.x, y, a.w, 42.0), &mut name, if dll { "DLL name, for example d3d9" } else { "Name" });
                    let field = r(a.x, y + 54.0, a.w, 42.0);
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
                });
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
            Dialog::Reset { id, name, plan, mut erase, mut sure } => {
                let text = plan.get().map_or("Looking at the files on drive C:…".into(), |p| reset_text(p, erase, &self.snap.state.apps, &id));
                let w = text_w(ui);
                let extra = 50.0 + if erase { 56.0 } else { 0.0 };
                let h = ui.para_height(&text, w, T_BODY) + extra;
                let (a, foot) = ui.dialog(&format!("Reset {name}?"), Some(("warning", t.warn)), 468.0, h);
                if let Some(i) = ui.tabs("reset-kind", a.x, a.y, a.w, &["Keep my files", "Erase everything"], erase as usize) {
                    (erase, sure) = (i == 1, false);
                }
                ui.dialog_text(r(a.x, a.y + 50.0, a.w, a.h - extra), &text);
                if erase {
                    let b = r(a.x, a.bottom() - 48.0, a.w, 46.0);
                    ui.label_fit("Delete my files on drive C: too", b.x, b.y + 28.0, T_BODY, Semibold, t.text, b.w - 56.0);
                    ui.toggle("reset-sure", b.right() - 42.0, b.y + 23.0, sure);
                    if ui.tap(b) {
                        sure = !sure;
                    }
                }
                let yes = if erase { "Erase and reset" } else { "Reset" };
                match buttons(ui, foot, yes, Kind::Danger, plan.get().is_some() && (sure || !erase)) {
                    (true, _) => self.act(ui, Act::ResetEnv(id, !erase)),
                    (_, true) => {}
                    _ => {
                        ui.busy |= plan.get().is_none();
                        self.dialog = Some(Dialog::Reset { id, name, plan, erase, sure });
                    }
                }
            }
            Dialog::Start => self.start_menu(ui),
            Dialog::Activity => self.activity_panel(ui),
        }
    }
    /// Opens the question before a reset.
    pub(crate) fn ask_reset(&mut self, id: &str, name: &str) {
        let plan = Arc::new(OnceLock::new());
        let (svc, to, env) = (self.svc.clone(), plan.clone(), id.to_string());
        let look = move || drop(to.set(svc.reset_plan(&env)));
        if cfg!(test) {
            look();
        } else {
            std::thread::spawn(look);
        }
        self.dialog = Some(Dialog::Reset { id: id.into(), name: name.into(), plan, erase: false, sure: false });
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
            Act::ResetEnv(id, keep) => self.svc.reset_env(&id, keep),
            Act::DeleteFile(p) => self.svc.delete_file(&p),
            Act::Reinstall => self.svc.install_runtime(),
            Act::RestoreDesktop(all) => {
                self.desk_set(|d| if all { *d = Desktop::default() } else { d.restore_icons() });
                Ok(())
            }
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
        // One that a shortcut started in this very frame has not ended.
        let Some(s) = self.svc.session().filter(|s| s.phase() == Phase::Ended) else { return };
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
        self.paint_wall(ui, None);
        let (cx, cy) = (w / 2.0, h / 2.0 - 6.0);
        let pw = (w - 32.0).min(380.0);
        ui.glass_panel(r(cx - pw / 2.0, cy - 128.0, pw, 300.0), R_OVER, true);
        let id = s.launch.app_id.clone().unwrap_or_default();
        ui.cv.shadow(r(cx - 38.0, cy - 100.0, 76.0, 76.0).scaled(ui.s), 14.0 * ui.s, 24.0 * ui.s, 8.0 * ui.s, Color(0, 0, 0, 60));
        self.app_icon(ui, &id, &s.launch.title, r(cx - 38.0, cy - 100.0, 76.0, 76.0));
        let closing = s.phase() == Phase::Closing;
        ui.label_center(&s.launch.title, r(cx - pw / 2.0 + 16.0, cy - 8.0, pw - 32.0, 26.0), 20.0, Semibold, t.text);
        let secs = s.started.elapsed().as_secs();
        let msg = if closing {
            "Closing and saving…".to_string()
        } else if secs < 12 {
            "Starting Windows…".into()
        } else {
            format!("Still starting ({secs} s). The first start takes longer")
        };
        ui.label_center(&msg, r(cx - pw / 2.0 + 16.0, cy + 22.0, pw - 32.0, 22.0), T_BODY, Regular, t.text2);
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

/// Fields of a dialog. They scroll when the keyboard leaves too little room.
fn form(ui: &mut Ui, a: R, h: f32, draw: impl FnOnce(&mut Ui, f32)) {
    let b = a.inset(-3.0);
    let y = ui.begin_scroll("form", b) + 3.0;
    draw(ui, y);
    ui.end_scroll("form", b, y + h.min(if a.h >= h { 0.0 } else { h }));
}
/// Says exactly what a reset deletes and what it keeps.
pub(crate) fn reset_text(p: &Plan, erase: bool, apps: &[winos_runtime::core::model::App], env: &str) -> String {
    let line = |x: &Part| format!("\n-  {} ({} file{}, {})", x.name, x.files, if x.files == 1 { "" } else { "s" }, crate::screens::size_text(x.bytes));
    let list = |v: &[Part]| v.iter().map(line).collect::<String>();
    let mut o = String::from("DELETED\n-  The registry and all Windows settings\n-  C:\\windows, with everything added to it");
    o += &if p.programs.is_empty() { "\n-  Installed programs: none found".into() } else { list(&p.programs) };
    let gone: Vec<&str> = apps.iter().filter(|a| a.env_id == env && winos_runtime::reset::leaves_library(&a.path, !erase)).map(|a| a.name.as_str()).collect();
    if !gone.is_empty() {
        o += &format!("\n-  In your library: {}", gone.join(", "));
    }
    let mine = if p.personal.is_empty() { "\n-  Drive C: has no files of yours".into() } else { list(&p.personal) };
    if erase {
        o += &format!("\n\nYOUR FILES, ALSO DELETED{mine}\n\nKEPT\n-  Drive D: and the files on your phone\n\nThis cannot be undone. Make a backup first if you are not sure.");
    } else {
        o += &format!("\n-  Start menu shortcuts\n\nKEPT{mine}\n-  Drive D: and the files on your phone\n\nDeleted things cannot be brought back. Files that you saved inside a program's own folder go with the program.");
    }
    o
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
