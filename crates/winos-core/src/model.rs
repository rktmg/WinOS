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
        Gdi = "Software only (no 3D)"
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

/// Settings that apply to a running app. An app may override the global ones.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RunConfig {
    pub width: i32,
    pub height: i32,
    pub directx: DirectX,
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
            cpu: CpuPreset::Balanced,
            audio: true,
            audio_latency_ms: 60,
            esync: true,
            env: BTreeMap::new(),
            dll_overrides: BTreeMap::new(),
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
            c.width = c.width.clamp(320, 3840);
            c.height = c.height.clamp(200, 2160);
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
}
