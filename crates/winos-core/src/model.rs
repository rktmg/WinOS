//! Persistent data model.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const SCHEMA: u32 = 1;
pub const DEFAULT_ENV: &str = "main";

macro_rules! choice {
    ($(#[$m:meta])* $name:ident { $($(#[$vm:meta])* $v:ident = $label:literal),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
        #[serde(rename_all = "snake_case")]
        pub enum $name { $($(#[$vm])* $v),+ }
        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$v),+];
            pub fn label(self) -> &'static str { match self { $(Self::$v => $label),+ } }
        }
    };
}

choice!(Theme { #[default] System = "Follow system", Light = "Light", Dark = "Dark" });
choice!(
    /// How Direct3D calls are translated.
    DirectX {
        #[default] Auto = "Automatic",
        Dxvk2 = "DXVK 2.4.1 (Vulkan 1.3)",
        Dxvk1 = "DXVK 1.10.3 (Vulkan 1.1)",
        WineD3D = "WineD3D (built into Wine)",
        Gdi = "Software only (no 3D)",
        // Never stored: what the choices above become on a device without a Vulkan driver.
        WineGl = "Processor (OpenGL)"
    }
);
choice!(
    /// Which Mesa driver draws OpenGL.
    OpenGl {
        #[default] Software = "Software (llvmpipe)",
        Zink = "Zink on Vulkan (experimental)"
    }
);
choice!(
    /// Box64 tuning presets.
    CpuPreset { Stable = "Stable", #[default] Balanced = "Balanced", Fast = "Fast" }
);
choice!(WindowsVersion { #[default] Win10 = "Windows 10", Win11 = "Windows 11", Win81 = "Windows 8.1", Win7 = "Windows 7", WinXp = "Windows XP" });
choice!(
    PointerMode { #[default] Trackpad = "Trackpad", Direct = "Tap where you touch" }
);
choice!(SortBy { #[default] Recent = "Recently used", Name = "Name", Added = "Date added" });

impl WindowsVersion {
    /// Value understood by `winecfg /v`.
    pub fn wine_name(self) -> &'static str {
        match self {
            Self::Win10 => "win10",
            Self::Win11 => "win11",
            Self::Win81 => "win81",
            Self::Win7 => "win7",
            Self::WinXp => "winxp64",
        }
    }
}
impl CpuPreset {
    pub fn env(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Stable => &[
                ("BOX64_DYNAREC_SAFEFLAGS", "2"),
                ("BOX64_DYNAREC_FASTNAN", "0"),
                ("BOX64_DYNAREC_FASTROUND", "0"),
                ("BOX64_DYNAREC_X87DOUBLE", "1"),
                ("BOX64_DYNAREC_BIGBLOCK", "0"),
                ("BOX64_DYNAREC_STRONGMEM", "2"),
                ("BOX64_DYNAREC_CALLRET", "0"),
                ("BOX64_DYNAREC_WAIT", "0"),
                ("BOX64_DYNAREC_WEAKBARRIER", "0"),
            ],
            Self::Balanced => &[
                ("BOX64_DYNAREC_SAFEFLAGS", "2"),
                ("BOX64_DYNAREC_FASTNAN", "1"),
                ("BOX64_DYNAREC_FASTROUND", "0"),
                ("BOX64_DYNAREC_X87DOUBLE", "1"),
                ("BOX64_DYNAREC_BIGBLOCK", "1"),
                ("BOX64_DYNAREC_STRONGMEM", "1"),
                ("BOX64_DYNAREC_CALLRET", "0"),
                ("BOX64_DYNAREC_WAIT", "1"),
                ("BOX64_DYNAREC_WEAKBARRIER", "1"),
            ],
            Self::Fast => &[
                ("BOX64_DYNAREC_SAFEFLAGS", "1"),
                ("BOX64_DYNAREC_FASTNAN", "1"),
                ("BOX64_DYNAREC_FASTROUND", "1"),
                ("BOX64_DYNAREC_X87DOUBLE", "0"),
                ("BOX64_DYNAREC_BIGBLOCK", "3"),
                ("BOX64_DYNAREC_STRONGMEM", "0"),
                ("BOX64_DYNAREC_CALLRET", "1"),
                ("BOX64_DYNAREC_WAIT", "1"),
                ("BOX64_DYNAREC_WEAKBARRIER", "2"),
                ("BOX64_DYNAREC_FORWARD", "512"),
                ("BOX64_DYNAREC_NATIVEFLAGS", "1"),
            ],
        }
    }
}

/// Screen sizes offered in the interface.
pub const RESOLUTIONS: &[(i32, i32)] = &[(800, 600), (1024, 768), (1280, 720), (1280, 800), (1600, 900), (1920, 1080)];
/// Smallest and largest Windows desktop that can be chosen, Native and Custom included.
pub const SIZE_MIN: (i32, i32) = (640, 480);
pub const SIZE_MAX: (i32, i32) = (3840, 2160);
/// How the Windows desktop size is chosen. Native is stored as 0 x 0, so the saved settings
/// keep their shape: a size that is not a preset is a custom one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenMode {
    Native,
    Custom,
    Preset,
}
/// Whether a width and height are inside the supported range.
pub fn size_supported(w: i32, h: i32) -> bool {
    (SIZE_MIN.0..=SIZE_MAX.0).contains(&w) && (SIZE_MIN.1..=SIZE_MAX.1).contains(&h)
}

/// Settings that apply to a running app. An app may override the global ones.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RunConfig {
    pub width: i32,
    pub height: i32,
    pub directx: DirectX,
    pub opengl: OpenGl,
    pub cpu: CpuPreset,
    pub audio: bool,
    /// Requested audio buffer in milliseconds.
    pub audio_latency_ms: u32,
    pub esync: bool,
    pub env: BTreeMap<String, String>,
    /// DLL name to Wine load order (`native,builtin`, `builtin`, `disabled`).
    pub dll_overrides: BTreeMap<String, String>,
}
impl Default for RunConfig {
    fn default() -> Self {
        Self {
            width: 1280,
            height: 720,
            directx: DirectX::Auto,
            opengl: OpenGl::Software,
            cpu: CpuPreset::Balanced,
            audio: true,
            audio_latency_ms: 60,
            esync: true,
            env: BTreeMap::new(),
            dll_overrides: BTreeMap::new(),
        }
    }
}
impl RunConfig {
    pub fn screen_mode(&self) -> ScreenMode {
        if (self.width, self.height) == (0, 0) {
            ScreenMode::Native
        } else if RESOLUTIONS.contains(&(self.width, self.height)) {
            ScreenMode::Preset
        } else {
            ScreenMode::Custom
        }
    }
    /// The Windows desktop size for a display of `display` pixels. Native takes the display's own
    /// size, its longer side as the width, and falls back to 1280 x 720 when the size is not known.
    pub fn desktop_size(&self, display: (i32, i32)) -> (i32, i32) {
        match self.screen_mode() {
            ScreenMode::Native if display.0 > 0 && display.1 > 0 => {
                let (long, short) = (display.0.max(display.1), display.0.min(display.1));
                (long.clamp(SIZE_MIN.0, SIZE_MAX.0), short.clamp(SIZE_MIN.1, SIZE_MAX.1))
            }
            ScreenMode::Native => (1280, 720),
            ScreenMode::Preset | ScreenMode::Custom => (self.width, self.height),
        }
    }
}

choice!(AppKind { #[default] Program = "Program", Installer = "Installer" });

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct App {
    pub id: String,
    pub name: String,
    pub kind: AppKind,
    /// Windows path, for example `C:\Program Files\App\app.exe`.
    pub path: String,
    pub args: String,
    pub env_id: String,
    /// `x86`, `x64` or another machine name from the PE header.
    pub arch: String,
    pub publisher: String,
    pub favorite: bool,
    pub added: u64,
    pub last_run: u64,
    pub runs: u32,
    /// Set when the last start ended before a window appeared.
    pub last_error: Option<String>,
    /// `None` uses the global configuration.
    pub config: Option<RunConfig>,
}
impl Default for App {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            kind: AppKind::Program,
            path: String::new(),
            args: String::new(),
            env_id: DEFAULT_ENV.into(),
            arch: String::new(),
            publisher: String::new(),
            favorite: false,
            added: 0,
            last_run: 0,
            runs: 0,
            last_error: None,
            config: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Environment {
    pub id: String,
    pub name: String,
    pub windows: WindowsVersion,
    pub created: u64,
    /// DirectX files currently installed in the prefix.
    pub directx_installed: String,
}

choice!(IconSize { Small = "Small", #[default] Medium = "Medium", Large = "Large" });
choice!(IconSpacing { Compact = "Compact", #[default] Normal = "Normal", Wide = "Wide" });
choice!(
    /// Where the Dashboard lies. In portrait it shares one column with the icons, in landscape it has its own.
    DashSide { #[default] After = "Right, or below the icons", Before = "Left, or above the icons" }
);
choice!(DeskLayout { #[default] Auto = "Follow the screen", Portrait = "Always portrait", Landscape = "Always landscape" });
choice!(WindowFit { #[default] Auto = "Fit to the screen", Full = "Always maximized" });

/// Sections that can have a shortcut or a taskbar button. A program's key is `app:` and its id.
pub const SECTIONS: [&str; 6] = ["apps", "add", "files", "settings", "runtime", "diagnostics"];

/// How the desktop, its Dashboard and the taskbar look, and which shortcuts they have.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Desktop {
    pub dashboard: bool,
    pub collapsed: bool,
    pub side: DashSide,
    /// The introduction, which is only for an empty library. Closing it turns this off.
    pub add_card: bool,
    pub recent: bool,
    pub wine: bool,
    pub graphics: bool,
    pub storage: bool,
    pub activity: bool,
    pub icons: bool,
    pub icon_size: IconSize,
    pub spacing: IconSpacing,
    /// Names beside or below the taskbar icons.
    pub labels: bool,
    pub bar_size: IconSize,
    /// Marks open and active windows in the taskbar.
    pub marks: bool,
    pub pins: Vec<String>,
    pub layout: DeskLayout,
    pub windows: WindowFit,
    /// Order chosen by the user. Empty keeps the automatic one, where the programs used last come first.
    pub order: Vec<String>,
    pub hidden: Vec<String>,
    /// Keys without a shortcut. New programs are not in it, so they get one.
    pub removed: Vec<String>,
    /// Names given to shortcuts. The program itself keeps its name.
    pub names: BTreeMap<String, String>,
}
impl Default for Desktop {
    fn default() -> Self {
        Self {
            dashboard: true,
            collapsed: false,
            side: DashSide::After,
            add_card: true,
            recent: true,
            wine: true,
            graphics: true,
            storage: true,
            activity: true,
            icons: true,
            icon_size: IconSize::Medium,
            spacing: IconSpacing::Normal,
            labels: true,
            bar_size: IconSize::Medium,
            marks: true,
            pins: SECTIONS.map(String::from).into(),
            layout: DeskLayout::Auto,
            windows: WindowFit::Auto,
            order: vec![],
            hidden: vec![],
            removed: vec!["apps".into(), "settings".into()],
            names: BTreeMap::new(),
        }
    }
}
/// The program a key stands for.
pub fn key_app(key: &str) -> Option<&str> {
    key.strip_prefix("app:")
}
impl Desktop {
    /// Everything that could have a shortcut, in the automatic order.
    fn all(apps: &[App]) -> Vec<String> {
        let mut l: Vec<&App> = apps.iter().collect();
        l.sort_by_key(|a| (!a.favorite, std::cmp::Reverse((a.last_run, a.added))));
        let first = ["files", "runtime", "diagnostics", "apps", "settings"].map(String::from);
        first.into_iter().chain(l.iter().map(|a| format!("app:{}", a.id))).chain(["add".into()]).collect()
    }
    /// Keys of all shortcuts, hidden ones included.
    pub fn shortcuts(&self, apps: &[App]) -> Vec<String> {
        let all = Self::all(apps);
        let mut l: Vec<String> = self.order.iter().filter(|k| all.contains(k)).cloned().collect();
        l.extend(all.into_iter().filter(|k| !self.order.contains(k)));
        l.retain(|k| !self.removed.contains(k));
        l
    }
    /// Shortcuts on the desktop.
    pub fn visible(&self, apps: &[App]) -> Vec<String> {
        let mut l = self.shortcuts(apps);
        l.retain(|k| !self.hidden.contains(k));
        l
    }
    /// What has no shortcut.
    pub fn missing(&self, apps: &[App]) -> Vec<String> {
        let mut l = Self::all(apps);
        l.retain(|k| self.removed.contains(k));
        l
    }
    /// Puts a shortcut in front of another one, or at the end. From then on the order is the user's.
    pub fn move_before(&mut self, apps: &[App], key: &str, before: Option<&str>) {
        let mut l = self.shortcuts(apps);
        if before == Some(key) || !l.iter().any(|k| k == key) {
            return;
        }
        l.retain(|k| k != key);
        let at = before.and_then(|b| l.iter().position(|k| k == b)).unwrap_or(l.len());
        l.insert(at, key.into());
        self.order = l;
    }
    pub fn hide(&mut self, key: &str, hide: bool) {
        self.hidden.retain(|k| k != key);
        if hide {
            self.hidden.push(key.into());
        }
    }
    /// Takes a shortcut away. The program stays installed and in the library.
    pub fn remove(&mut self, key: &str) {
        self.hide(key, false);
        self.order.retain(|k| k != key);
        self.names.remove(key);
        if !self.removed.iter().any(|k| k == key) {
            self.removed.push(key.into());
        }
    }
    pub fn add(&mut self, key: &str) {
        self.hide(key, false);
        self.removed.retain(|k| k != key);
    }
    /// An empty name brings back the original one.
    pub fn rename(&mut self, key: &str, name: &str) {
        let name: String = name.trim().chars().filter(|c| !c.is_control()).take(60).collect();
        if name.is_empty() {
            self.names.remove(key);
        } else {
            self.names.insert(key.into(), name);
        }
    }
    pub fn pin(&mut self, key: &str, pin: bool) {
        self.pins.retain(|k| k != key);
        if pin {
            self.pins.push(key.into());
        }
    }
    /// Moves a taskbar button by one place.
    pub fn move_pin(&mut self, key: &str, later: bool) {
        if let Some(i) = self.pins.iter().position(|k| k == key) {
            let j = if later { i + 1 } else { i.wrapping_sub(1) };
            if j < self.pins.len() {
                self.pins.swap(i, j);
            }
        }
    }
    /// Icons, their order, names and size as they were at first. Taskbar and Dashboard stay.
    pub fn restore_icons(&mut self) {
        let d = Self::default();
        (self.icons, self.icon_size, self.spacing) = (d.icons, d.icon_size, d.spacing);
        (self.order, self.hidden, self.removed, self.names) = (d.order, d.hidden, d.removed, d.names);
    }
    /// Forgets programs that left the library, so a new one with the same id starts fresh.
    pub fn clean(&mut self, apps: &[App]) {
        let known = |k: &String| SECTIONS.contains(&k.as_str()) || key_app(k).is_some_and(|id| apps.iter().any(|a| a.id == id));
        for l in [&mut self.order, &mut self.hidden, &mut self.removed, &mut self.pins] {
            let mut seen = std::collections::HashSet::new();
            l.retain(|k| known(k) && seen.insert(k.clone()));
        }
        self.names.retain(|k, _| known(k));
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: Theme,
    pub run: RunConfig,
    pub pointer: PointerMode,
    /// Percent.
    pub pointer_speed: u32,
    pub show_controls: bool,
    pub keep_awake: bool,
    pub list_view: bool,
    pub sort: SortBy,
    pub logging: bool,
    pub box64: String,
    /// Light title bars in Windows programs. Off keeps Wine's own look.
    pub modern_windows: bool,
    pub desktop: Desktop,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            run: RunConfig::default(),
            pointer: PointerMode::Trackpad,
            pointer_speed: 100,
            show_controls: false,
            keep_awake: true,
            list_view: false,
            sort: SortBy::Recent,
            logging: false,
            box64: "0.4.4".into(),
            modern_windows: false,
            desktop: Desktop::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Activity {
    pub time: u64,
    pub text: String,
    pub ok: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct State {
    pub schema: u32,
    pub settings: Settings,
    pub apps: Vec<App>,
    pub envs: Vec<Environment>,
    pub activity: Vec<Activity>,
    /// Result of the last real start of a Windows program after setup.
    pub start_check: Option<Activity>,
}
impl State {
    pub fn app(&self, id: &str) -> Option<&App> {
        self.apps.iter().find(|a| a.id == id)
    }
    pub fn app_mut(&mut self, id: &str) -> Option<&mut App> {
        self.apps.iter_mut().find(|a| a.id == id)
    }
    pub fn env(&self, id: &str) -> Option<&Environment> {
        self.envs.iter().find(|e| e.id == id)
    }
    pub fn config_for(&self, app: &App) -> RunConfig {
        app.config.clone().unwrap_or_else(|| self.settings.run.clone())
    }
    pub fn log(&mut self, time: u64, ok: bool, text: impl Into<String>) {
        self.activity.insert(0, Activity { time, text: text.into(), ok });
        self.activity.truncate(40);
    }
    /// Brings loaded data back into valid ranges and upgrades old schemas.
    pub fn normalize(&mut self) {
        self.schema = SCHEMA;
        let fix = |c: &mut RunConfig| {
            // 0 x 0 is Native: the size comes from the phone at launch.
            if (c.width, c.height) != (0, 0) {
                c.width = c.width.clamp(320, 3840);
                c.height = c.height.clamp(200, 2160);
            }
            c.audio_latency_ms = c.audio_latency_ms.clamp(10, 500);
            c.env.retain(|k, _| valid_env_name(k));
        };
        fix(&mut self.settings.run);
        self.settings.pointer_speed = self.settings.pointer_speed.clamp(25, 400);
        self.apps.iter_mut().filter_map(|a| a.config.as_mut()).for_each(fix);
        let mut seen = std::collections::HashSet::new();
        self.apps.retain(|a| valid_id(&a.id) && valid_id(&a.env_id) && seen.insert(a.id.clone()));
        let mut seen = std::collections::HashSet::new();
        self.envs.retain(|e| valid_id(&e.id) && seen.insert(e.id.clone()));
        self.settings.desktop.clean(&self.apps);
    }
}

/// Ids become directory names, so only a narrow alphabet is accepted.
pub fn valid_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 48 && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
pub fn valid_env_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && !s.as_bytes()[0].is_ascii_digit()
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        // Loader variables would let an app profile replace WinOS's own runtime paths.
        && !matches!(s, "LD_PRELOAD" | "LD_LIBRARY_PATH" | "WINEPREFIX" | "PATH" | "HOME" | "DISPLAY" | "BOX64_LD_LIBRARY_PATH")
}
pub fn make_id(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let mut s: String = name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    while s.contains("--") {
        s = s.replace("--", "-");
    }
    let s = s.trim_matches('-').chars().take(32).collect::<String>();
    let base = if s.is_empty() { "app".to_string() } else { s };
    (1..).map(|i| if i == 1 { base.clone() } else { format!("{base}-{i}") }).find(|c| !taken(c)).unwrap()
}
pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ids_are_unique_and_safe() {
        assert_eq!(make_id("7-Zip (64 bit)", |_| false), "7-zip-64-bit");
        assert_eq!(make_id("नेपाली", |_| false), "app");
        assert_eq!(make_id("a", |s| s == "a"), "a-2");
        assert!(!valid_id("../x"));
    }
    #[test]
    fn normalize_repairs_bad_data() {
        let mut s = State::default();
        s.settings.run.width = -5;
        s.settings.run.env.insert("LD_PRELOAD".into(), "x".into());
        s.apps.push(App { id: "../../x".into(), ..App::default() });
        s.apps.push(App { id: "ok".into(), ..App::default() });
        s.apps.push(App { id: "ok".into(), ..App::default() });
        s.normalize();
        assert_eq!((s.settings.run.width, s.apps.len(), s.settings.run.env.len()), (320, 1, 0));
    }
    #[test]
    fn missing_fields_take_defaults() {
        let s: State = serde_json::from_str(r#"{"apps":[{"id":"a","name":"A"}]}"#).unwrap();
        assert_eq!(s.apps[0].env_id, DEFAULT_ENV);
        assert_eq!(s.settings.run.width, 1280);
    }
    fn library() -> Vec<App> {
        [("a", 1), ("b", 3), ("c", 2)].map(|(id, last_run)| App { id: id.into(), name: id.into(), last_run, ..App::default() }).into()
    }
    #[test]
    fn shortcuts_follow_use_until_they_are_moved() {
        let (mut apps, mut d) = (library(), Desktop::default());
        assert_eq!(d.shortcuts(&apps), ["files", "runtime", "diagnostics", "app:b", "app:c", "app:a", "add"]);
        d.move_before(&apps, "app:a", Some("files"));
        apps[2].last_run = 9;
        assert_eq!(d.shortcuts(&apps), ["app:a", "files", "runtime", "diagnostics", "app:b", "app:c", "add"], "the user's order stays");
        d.move_before(&apps, "files", None);
        assert_eq!(d.shortcuts(&apps).last().unwrap(), "files");
        d.move_before(&apps, "app:a", Some("app:a"));
        d.move_before(&apps, "unknown", None);
        assert_eq!(d.shortcuts(&apps).len(), 7);
        apps.push(App { id: "new".into(), ..App::default() });
        assert!(d.visible(&apps).contains(&"app:new".to_string()), "a new program gets a shortcut");
        d.restore_icons();
        assert_eq!(d, Desktop::default());
    }
    #[test]
    fn hidden_and_removed_shortcuts_come_back_and_never_touch_programs() {
        let (apps, mut d) = (library(), Desktop::default());
        d.rename("app:b", "  Mine\n ");
        assert_eq!(d.names["app:b"], "Mine");
        d.hide("app:b", true);
        assert!(!d.visible(&apps).contains(&"app:b".into()) && d.shortcuts(&apps).contains(&"app:b".into()));
        d.hide("app:b", false);
        assert!(d.visible(&apps).contains(&"app:b".into()));
        d.remove("app:b");
        assert!(!d.shortcuts(&apps).contains(&"app:b".into()) && d.missing(&apps).contains(&"app:b".into()));
        d.add("app:b");
        d.add("settings");
        assert!(d.visible(&apps).contains(&"app:b".into()) && d.visible(&apps).contains(&"settings".into()));
        assert_eq!(apps, library());
    }
    #[test]
    fn pins_move_and_forget_programs_that_are_gone() {
        let (mut apps, mut d) = (library(), Desktop::default());
        d.pin("app:a", true);
        d.pin("app:a", true);
        assert_eq!(d.pins.len(), 7);
        d.move_pin("app:a", false);
        d.move_pin("apps", false);
        assert_eq!((d.pins[5].as_str(), d.pins[0].as_str()), ("app:a", "apps"));
        d.hide("app:a", true);
        d.rename("app:a", "x");
        d.move_before(&apps, "app:a", None);
        apps.remove(0);
        d.clean(&apps);
        assert!(d.pins.len() == 6 && d.hidden.is_empty() && d.names.is_empty() && !d.order.contains(&"app:a".into()));
    }
    #[test]
    fn the_desktop_survives_saving_and_older_data_gets_defaults() {
        let mut s = State { apps: library(), ..State::default() };
        let d = &mut s.settings.desktop;
        (d.dashboard, d.labels, d.icon_size, d.side) = (false, true, IconSize::Large, DashSide::Before);
        d.hide("files", true);
        d.pin("diagnostics", false);
        let mut back: State = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        back.normalize();
        assert_eq!(back.settings, s.settings);
        let old: State = serde_json::from_str(r#"{"settings":{"theme":"dark"}}"#).unwrap();
        assert_eq!((old.settings.theme, old.settings.desktop), (Theme::Dark, Desktop::default()));
    }

    #[test]
    fn desktop_size_follows_the_chosen_mode() {
        let mut c = RunConfig::default();
        assert_eq!(c.screen_mode(), ScreenMode::Preset);
        assert_eq!(c.desktop_size((2400, 1080)), (1280, 720), "a preset ignores the screen");
        (c.width, c.height) = (0, 0);
        assert_eq!(c.screen_mode(), ScreenMode::Native);
        assert_eq!(c.desktop_size((1080, 2400)), (2400, 1080), "native takes the longer side as the width");
        assert_eq!(c.desktop_size((0, 0)), (1280, 720), "native falls back when the screen is not known");
        assert_eq!(c.desktop_size((8000, 4000)), (3840, 2160), "native stays inside the supported range");
        (c.width, c.height) = (1000, 700);
        assert_eq!(c.screen_mode(), ScreenMode::Custom);
        assert_eq!(c.desktop_size((2400, 1080)), (1000, 700));
    }
    #[test]
    fn supported_sizes_have_limits() {
        assert!(size_supported(640, 480) && size_supported(3840, 2160));
        assert!(!size_supported(639, 480) && !size_supported(640, 2161) && !size_supported(0, 0));
    }
    /// Fresh installs show taskbar names; a saved choice, including Off, is kept on update.
    #[test]
    fn taskbar_names_are_on_for_fresh_installs_and_saved_choices_stay() {
        assert!(Desktop::default().labels);
        let mut saved = serde_json::to_value(Settings::default()).unwrap();
        saved["desktop"]["labels"] = serde_json::json!(false);
        let back: Settings = serde_json::from_value(saved).unwrap();
        assert!(!back.desktop.labels);
        let old: Settings = serde_json::from_value(serde_json::json!({ "desktop": { "dashboard": true } })).unwrap();
        assert!(old.desktop.labels && old.desktop.dashboard);
    }
    #[test]
    fn saved_presets_keep_working_without_the_new_field() {
        let old: RunConfig = serde_json::from_str(r#"{"width":1600,"height":900}"#).unwrap();
        assert_eq!((old.screen_mode(), old.width, old.height), (ScreenMode::Preset, 1600, 900));
    }
}
