//! The only entry point the interface uses. Slow work runs as one background job at a time.
use crate::audio::Output;
use crate::install::{self, Component};
use crate::probe::Device;
use crate::session::{self, Launch, Phase, Session};
use crate::window_look::{self, Look};
use crate::{environment, process};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use winos_core::archive;
use winos_core::assets::Assets;
use winos_core::model::*;
use winos_core::paths::{dir_size, disk_space, is_inside, safe_file_name, Paths};
use winos_core::pe::{self, Icon};
use winos_core::store::{Loaded, Store};
use winos_core::{invalid, Error, IoContext, Result};

/// Something the user is about to add to the library.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Draft {
    pub name: String,
    pub path: String,
    pub args: String,
    pub kind: AppKind,
    pub arch: String,
    pub publisher: String,
    pub env_id: String,
    pub warning: Option<String>,
    pub icon: Option<Icon>,
    /// Other programs found in the same archive.
    pub others: Vec<String>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    None,
    Draft(Box<Draft>),
    /// Programs that appeared after an installer finished.
    Installed(Vec<(String, String, String)>, String),
    File(PathBuf),
}
#[derive(Clone, Debug)]
pub struct Job {
    pub title: String,
    pub detail: String,
    pub progress: f32,
    pub done: bool,
    pub error: Option<String>,
    pub outcome: Outcome,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Storage {
    pub runtime: u64,
    pub envs: u64,
    pub shared: u64,
    pub backups: u64,
    pub free: u64,
    pub total: u64,
}
#[derive(Clone)]
pub struct Snapshot {
    pub state: State,
    pub job: Option<Job>,
    pub ready: bool,
    pub device: Device,
    pub storage: Storage,
    pub components: Vec<Component>,
}

struct Inner {
    state: State,
    job: Option<Job>,
    ready: bool,
    device: Device,
    storage: Storage,
    components: Vec<Component>,
    session: Option<Arc<Session>>,
    phone: Option<PathBuf>,
    utc_offset: i32,
}
pub struct Service {
    pub paths: Paths,
    assets: Assets,
    store: Store,
    audio: Arc<dyn Output>,
    inner: Mutex<Inner>,
    cancel: Mutex<Arc<AtomicBool>>,
    rev: AtomicU64,
}

fn copy_limited(from: &mut dyn std::io::Read, to: &Path, cancel: &AtomicBool, pr: &mut dyn FnMut(u64)) -> Result<u64> {
    use std::io::Write;
    let mut f = File::create(to).ctx("Could not copy the file")?;
    let (mut b, mut n) = (vec![0u8; 1 << 18], 0u64);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        match from.read(&mut b).ctx("Could not read the file")? {
            0 => break,
            k => f.write_all(&b[..k]).ctx("Could not copy the file")?,
        }
        n = f.metadata().map_or(n, |m| m.len());
        pr(n);
    }
    Ok(n)
}
fn same_file(a: &Path, b: &Path) -> bool {
    use std::io::Read;
    let (Ok(mut x), Ok(mut y)) = (File::open(a), File::open(b)) else { return false };
    if x.metadata().map(|m| m.len()).ok() != y.metadata().map(|m| m.len()).ok() {
        return false;
    }
    let (mut p, mut q) = (vec![0u8; 1 << 16], vec![0u8; 1 << 16]);
    loop {
        let Ok(n) = x.read(&mut p) else { return false };
        if n == 0 {
            return true;
        }
        if y.read_exact(&mut q[..n]).is_err() || p[..n] != q[..n] {
            return false;
        }
    }
}
/// `name.ext`, `name (2).ext`, ... in `dir`.
fn free_name(dir: &Path, name: &str) -> PathBuf {
    let p = Path::new(name);
    let (stem, ext) = (p.file_stem().unwrap_or_default().to_string_lossy(), p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default());
    (1..).map(|i| dir.join(if i == 1 { name.to_string() } else { format!("{stem} ({i}){ext}") })).find(|p| !p.exists()).unwrap()
}

impl Service {
    pub fn new(files: PathBuf, assets: Assets, audio: Arc<dyn Output>, device: Device) -> Arc<Self> {
        let paths = Paths::new(files);
        let _ = std::fs::create_dir_all(&paths.files);
        let store = Store::new(paths.state());
        let (mut state, how) = store.load();
        match how {
            Loaded::Recovered(_) => state.log(now(), false, "Settings were damaged and restored from the last good copy"),
            Loaded::Reset(_) => state.log(now(), false, "Settings were damaged and reset. The old file was kept"),
            _ => {}
        }
        if state.envs.is_empty() {
            state.envs.push(Environment { id: DEFAULT_ENV.into(), name: "Main".into(), created: now(), ..Environment::default() });
        }
        let s = Arc::new(Self {
            inner: Mutex::new(Inner {
                state,
                job: None,
                ready: install::is_ready(&paths),
                device,
                storage: Storage::default(),
                components: install::components(&paths),
                session: None,
                phone: None,
                utc_offset: 0,
            }),
            assets,
            store,
            audio,
            cancel: Mutex::new(Arc::new(AtomicBool::new(false))),
            rev: AtomicU64::new(1),
            paths,
        });
        // A crash or a killed app can leave guest processes behind.
        process::finish(&s.paths.rootfs(), Duration::ZERO);
        s.refresh_storage();
        s
    }
    /// Changes whenever something visible changed.
    pub fn revision(&self) -> u64 {
        self.rev.load(Ordering::Relaxed)
    }
    fn touch(&self) {
        self.rev.fetch_add(1, Ordering::Relaxed);
    }
    pub fn snapshot(&self) -> Snapshot {
        let i = self.inner.lock().unwrap();
        Snapshot { state: i.state.clone(), job: i.job.clone(), ready: i.ready, device: i.device.clone(), storage: i.storage, components: i.components.clone() }
    }
    pub fn session(&self) -> Option<Arc<Session>> {
        self.inner.lock().unwrap().session.clone()
    }
    /// Host facts that only the Android layer knows.
    pub fn set_host(&self, phone: Option<PathBuf>, utc_offset: i32) {
        let mut i = self.inner.lock().unwrap();
        (i.phone, i.utc_offset) = (phone, utc_offset);
    }
    pub fn set_phone(&self, p: Option<PathBuf>) {
        self.inner.lock().unwrap().phone = p;
        self.touch();
    }
    pub fn set_gpu_name(&self, n: &str) {
        self.inner.lock().unwrap().device.set_gpu(n);
        self.touch();
    }
    /// Changes the persistent state and saves it.
    pub fn update(&self, f: impl FnOnce(&mut State)) {
        let mut i = self.inner.lock().unwrap();
        f(&mut i.state);
        i.state.normalize();
        if let Err(e) = self.store.save(&i.state) {
            eprintln!("state: {e}");
        }
        drop(i);
        self.touch();
    }
    pub fn refresh_storage(self: &Arc<Self>) {
        let me = self.clone();
        let _ = std::thread::Builder::new().name("winos-size".into()).spawn(move || {
            let p = &me.paths;
            let (free, total) = disk_space(&p.files).unwrap_or((0, 0));
            let s = Storage { runtime: dir_size(&p.rootfs()), envs: dir_size(&p.envs()), shared: dir_size(&p.shared()), backups: dir_size(&p.backups()), free, total };
            me.inner.lock().unwrap().storage = s;
            me.touch();
        });
    }

    // ---- jobs ------------------------------------------------------------
    fn job(self: &Arc<Self>, title: &str, f: impl FnOnce(&Arc<Self>, &AtomicBool, install::Progress) -> Result<Outcome> + Send + 'static) -> Result<()> {
        {
            let mut i = self.inner.lock().unwrap();
            if i.job.as_ref().is_some_and(|j| !j.done) {
                return invalid("Please wait until the current task finishes");
            }
            if i.session.as_ref().is_some_and(|s| s.phase() != Phase::Ended) {
                return invalid("Close the running app first");
            }
            i.job = Some(Job { title: title.into(), detail: String::new(), progress: 0.0, done: false, error: None, outcome: Outcome::None });
        }
        let cancel = Arc::new(AtomicBool::new(false));
        *self.cancel.lock().unwrap() = cancel.clone();
        self.touch();
        let (me, title) = (self.clone(), title.to_string());
        std::thread::Builder::new()
            .name("winos-job".into())
            .spawn(move || {
                let r = f(&me, &cancel, &mut |p, text| {
                    if let Some(j) = &mut me.inner.lock().unwrap().job {
                        j.progress = p;
                        if j.detail != text {
                            j.detail = text.into();
                        }
                    }
                    me.touch();
                });
                let (error, outcome) = match r {
                    Ok(o) => (None, o),
                    Err(e) => (Some(e.to_string()), Outcome::None),
                };
                if let Some(e) = &error {
                    let t = format!("{title}: {e}");
                    me.update(|s| s.log(now(), false, t));
                }
                {
                    let mut i = me.inner.lock().unwrap();
                    i.ready = install::is_ready(&me.paths);
                    i.components = install::components(&me.paths);
                    if let Some(j) = &mut i.job {
                        (j.done, j.error, j.outcome, j.progress) = (true, error, outcome, 1.0);
                    }
                }
                me.refresh_storage();
                me.touch();
            })
            .ctx("Could not start the task")?;
        Ok(())
    }
    pub fn cancel_job(&self) {
        self.cancel.lock().unwrap().store(true, Ordering::Relaxed);
    }
    /// Removes a finished job and returns it.
    pub fn take_job(&self) -> Option<Job> {
        let mut i = self.inner.lock().unwrap();
        let j = i.job.take_if(|j| j.done);
        drop(i);
        if j.is_some() {
            self.touch();
        }
        j
    }

    // ---- runtime ---------------------------------------------------------
    pub fn install_runtime(self: &Arc<Self>) -> Result<()> {
        self.job("Setting up Windows support", |me, cancel, pr| {
            install::install(&me.paths, &me.assets, cancel, &mut |p, t| pr(p * 0.9, t))?;
            pr(0.92, "Preparing your first environment");
            environment::create(&me.paths, &me.assets, DEFAULT_ENV)?;
            me.update(|s| {
                // System files are fresh, so Direct3D files are installed again at the next start.
                s.envs.iter_mut().for_each(|e| e.directx_installed.clear());
                s.start_check = None;
                s.log(now(), true, "Windows files are installed");
            });
            // Files alone prove nothing: open a real program before reporting success.
            me.check_start(cancel, pr)?;
            Ok(Outcome::None)
        })
    }
    /// Opens Wine's Notepad again and records whether its window appeared.
    pub fn test_start(self: &Arc<Self>) -> Result<()> {
        if !self.snapshot().ready {
            return invalid("Windows support is not set up yet");
        }
        self.job("Testing Windows support", |me, cancel, pr| me.check_start(cancel, pr).map(|_| Outcome::None))
    }
    fn check_start(&self, cancel: &AtomicBool, pr: install::Progress) -> Result<()> {
        const LIMIT: u64 = 240;
        pr(0.94, "Starting a test program");
        install::select_box64(&self.paths, &self.assets, &self.snapshot().state.settings.box64)?;
        environment::create(&self.paths, &self.assets, DEFAULT_ENV)?;
        environment::link_drives(&self.paths, DEFAULT_ENV, None)?;
        let l = Launch {
            title: "Start test".into(),
            app_id: None,
            env_id: DEFAULT_ENV.into(),
            argv: vec!["notepad".into()],
            dir: None,
            config: RunConfig { audio: false, ..RunConfig::default() },
            directx: DirectX::Gdi,
            logging: false,
            utc_offset: 0,
        };
        let s = Session::start(&self.paths, l, Arc::new(crate::audio::NullOutput), Arc::new(|| {}), Box::new(|_| {}))?;
        let window = || s.x.windows().iter().any(|w| w.class.eq_ignore_ascii_case("notepad.exe"));
        while !window() && s.phase() != Phase::Ended && s.started.elapsed().as_secs() < LIMIT && !cancel.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(100));
        }
        let (ok, secs) = (window(), s.started.elapsed().as_secs());
        let ended = s.phase() == Phase::Ended;
        s.close();
        while s.phase() != Phase::Ended && s.started.elapsed().as_secs() < LIMIT + 30 {
            std::thread::sleep(Duration::from_millis(50));
        }
        if cancel.load(Ordering::Relaxed) && !ok {
            return Err(Error::Cancelled);
        }
        let text = if ok {
            format!("A Windows program started in {secs} s")
        } else if ended {
            failure(&s, &pe::PeInfo::default(), false)
        } else {
            format!("The test program showed no window within {LIMIT} s")
        };
        let a = Activity { time: now(), text: text.clone(), ok };
        self.update(|st| {
            st.start_check = Some(a);
            if ok {
                st.log(now(), true, text.clone());
            }
        });
        if ok {
            Ok(())
        } else {
            invalid(format!("The files are installed, but Windows programs do not start. {text}\n\nShare the report from Diagnostics"))
        }
    }
    pub fn verify_runtime(&self) -> Vec<String> {
        install::verify(&self.paths)
    }
    pub fn import_component(self: &Arc<Self>, mut f: File, name: &str) -> Result<()> {
        let name = safe_file_name(name);
        self.job("Adding component", move |me, cancel, pr| {
            std::fs::create_dir_all(me.paths.components()).ctx("Could not store the component")?;
            let tmp = me.paths.components().join(".incoming");
            let r = copy_limited(&mut f, &tmp, cancel, &mut |_| pr(0.3, "Copying")).and_then(|_| {
                pr(0.6, "Checking");
                install::import_component(&me.paths, &tmp, &name, cancel)
            });
            let _ = std::fs::remove_file(tmp);
            let c = r?;
            me.update(|s| s.log(now(), true, format!("Added {} {}", c.kind, c.version)));
            Ok(Outcome::None)
        })
    }

    // ---- adding apps -----------------------------------------------------
    /// Copies a file picked in Android and prepares it for the library.
    pub fn import_file(self: &Arc<Self>, mut f: File, name: &str, env_id: &str) -> Result<()> {
        let (name, env_id) = (safe_file_name(name), env_id.to_string());
        self.job("Importing file", move |me, cancel, pr| {
            let size = f.metadata().map_or(0, |m| m.len());
            if let Some((free, _)) = disk_space(&me.paths.files) {
                if size.saturating_mul(2) > free {
                    return Err(Error::NoSpace { need_mb: (size * 2) >> 20, free_mb: free >> 20 });
                }
            }
            std::fs::create_dir_all(me.paths.shared()).ctx("Could not create the import folder")?;
            let to = free_name(&me.paths.shared(), &name);
            let r = copy_limited(&mut f, &to, cancel, &mut |n| pr(if size > 0 { n as f32 / size as f32 * 0.8 } else { 0.4 }, "Copying"));
            if let Err(e) = r {
                let _ = std::fs::remove_file(&to);
                return Err(e);
            }
            pr(0.85, "Reading program details");
            // Importing the same file again reuses the first copy.
            let first = me.paths.shared().join(&name);
            let to = if first != to && same_file(&first, &to) {
                let _ = std::fs::remove_file(&to);
                first
            } else {
                to
            };
            me.inspect_file(&to, &env_id, cancel).map(|d| Outcome::Draft(Box::new(d)))
        })
    }
    /// Prepares a program that is already in WinOS storage.
    pub fn add_existing(self: &Arc<Self>, host: PathBuf, env_id: &str) -> Result<()> {
        let env_id = env_id.to_string();
        self.job("Reading program", move |me, cancel, _| me.inspect_file(&host, &env_id, cancel).map(|d| Outcome::Draft(Box::new(d))))
    }
    fn inspect_file(&self, file: &Path, env_id: &str, cancel: &AtomicBool) -> Result<Draft> {
        let ext = file.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let stem = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let win = |f: &Path| environment::windows_path(&self.paths, env_id, f).ok_or(Error::Invalid("This location is not visible to Windows apps".into()));
        let mut d = Draft { name: stem.clone(), env_id: env_id.into(), ..Draft::default() };
        match ext.as_str() {
            "exe" => {}
            "msi" => {
                let mut head = [0u8; 8];
                let ok = File::open(file).and_then(|mut f| std::io::Read::read_exact(&mut f, &mut head)).is_ok();
                if !ok || head != [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1] {
                    return invalid("This MSI package is damaged");
                }
                (d.kind, d.path, d.arch) = (AppKind::Installer, win(file)?, "msi".into());
                return Ok(d);
            }
            "bat" | "cmd" => {
                d.path = win(file)?;
                d.arch = "script".into();
                return Ok(d);
            }
            "zip" => {
                let dir = free_name(&self.paths.shared(), &stem);
                let programs = unzip(file, &dir, cancel).inspect_err(|_| {
                    let _ = std::fs::remove_dir_all(&dir);
                })?;
                let Some(best) = programs.first() else {
                    return invalid("There is no Windows program in this ZIP. The files were kept on drive D:");
                };
                let mut x = self.inspect_file(best, env_id, cancel)?;
                x.others = programs.iter().skip(1).filter_map(|p| environment::windows_path(&self.paths, env_id, p)).take(20).collect();
                return Ok(x);
            }
            _ => return invalid("WinOS can open EXE, MSI, BAT and ZIP files"),
        }
        let i = pe::inspect(file)?;
        if i.is_dll {
            return invalid("This is a program library, not a program");
        }
        if !matches!(i.arch.as_str(), "x86" | "x64") {
            return invalid(format!("This program is built for {}, which this runtime does not support", i.arch));
        }
        if let Some(n) = [&i.product, &i.description].into_iter().find(|s| !s.is_empty()) {
            d.name = n.clone();
        }
        if i.dotnet {
            d.warning = Some("This program uses .NET. It needs Wine Mono installed in the environment first.".into());
        }
        d.kind = if i.installer { AppKind::Installer } else { AppKind::Program };
        (d.path, d.arch, d.publisher, d.icon) = (win(file)?, i.arch, i.company, i.icon);
        Ok(d)
    }
    /// Adds a draft to the library. Icons are stored as raw RGBA or PNG next to the state file.
    pub fn add_app(&self, d: &Draft) -> Result<String> {
        if d.name.trim().is_empty() {
            return invalid("Enter a name");
        }
        let mut id = String::new();
        self.update(|s| {
            id = make_id(&d.name, |c| s.app(c).is_some());
            s.apps.push(App {
                id: id.clone(),
                name: d.name.trim().into(),
                kind: d.kind,
                path: d.path.clone(),
                args: d.args.clone(),
                env_id: d.env_id.clone(),
                arch: d.arch.clone(),
                publisher: d.publisher.clone(),
                added: now(),
                ..App::default()
            });
            s.log(now(), true, format!("Added {}", d.name.trim()));
        });
        if let Some(i) = &d.icon {
            self.save_icon(&id, i)?;
        }
        Ok(id)
    }
    pub fn save_icon(&self, id: &str, i: &Icon) -> Result<()> {
        if !valid_id(id) {
            return invalid("Unknown app");
        }
        std::fs::create_dir_all(self.paths.icons()).ctx("Could not store the icon")?;
        let data = if i.png.is_empty() { [&i.w.to_le_bytes()[..], &i.h.to_le_bytes(), &i.rgba].concat() } else { i.png.clone() };
        std::fs::write(self.paths.icons().join(id), data).ctx("Could not store the icon")
    }
    pub fn icon_file(&self, id: &str) -> PathBuf {
        self.paths.icons().join(id)
    }
    /// Uses a picture picked by the user (PNG or ICO) as an app icon.
    pub fn set_icon(&self, id: &str, f: File) -> Result<()> {
        use std::io::Read;
        let mut d = vec![];
        f.take(8 << 20).read_to_end(&mut d).ctx("Could not read the picture")?;
        let icon = if d.starts_with(b"\x89PNG") { Some(Icon { png: d, ..Icon::default() }) } else { pe::parse_ico(&d) };
        let Some(icon) = icon else { return invalid("Choose a PNG or ICO picture") };
        self.save_icon(id, &icon)?;
        self.touch();
        Ok(())
    }
    /// Adds a program found after installation and reads its icon.
    pub fn add_installed(&self, name: &str, path: &str, args: &str, env_id: &str) -> Result<String> {
        let snap = self.snapshot();
        if let Some(a) = snap.state.apps.iter().find(|a| a.env_id == env_id && a.path.eq_ignore_ascii_case(path) && a.args == args) {
            return Ok(a.id.clone());
        }
        let info = environment::host_path(&self.paths, env_id, path).and_then(|h| pe::inspect(&h).ok()).unwrap_or_default();
        self.add_app(&Draft {
            name: name.into(),
            path: path.into(),
            args: args.into(),
            arch: info.arch,
            publisher: info.company,
            icon: info.icon,
            env_id: env_id.into(),
            ..Draft::default()
        })
    }
    /// Takes an app out of the library. Its files stay in the environment.
    pub fn remove_app(&self, id: &str) {
        if valid_id(id) {
            let _ = std::fs::remove_file(self.icon_file(id));
        }
        self.update(|s| {
            if let Some(i) = s.apps.iter().position(|a| a.id == id) {
                let a = s.apps.remove(i);
                s.log(now(), true, format!("Removed {} from the library", a.name));
            }
        });
    }
    /// Whether the program file of an app still exists.
    pub fn app_exists(&self, a: &App) -> bool {
        environment::host_path(&self.paths, &a.env_id, &a.path).is_some_and(|p| p.is_file())
    }

    // ---- running ---------------------------------------------------------
    pub fn launch(self: &Arc<Self>, id: &str) -> Result<()> {
        let snap = self.snapshot();
        let Some(app) = snap.state.app(id).cloned() else { return invalid("This app is no longer in the library") };
        let Some(host) = environment::host_path(&self.paths, &app.env_id, &app.path).filter(|p| p.is_file()) else {
            return invalid("The program file is missing. It may have been moved or uninstalled");
        };
        let mut argv = match host.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() {
            Some("msi") => vec!["msiexec".into(), "/i".into(), app.path.clone()],
            Some("bat" | "cmd") => vec!["cmd".into(), "/c".into(), app.path.clone()],
            _ => vec![app.path.clone()],
        };
        argv.extend(session::split_args(&app.args));
        self.start(Launch {
            title: app.name.clone(),
            app_id: Some(app.id.clone()),
            env_id: app.env_id.clone(),
            argv,
            dir: host.parent().map(Path::to_path_buf),
            config: snap.state.config_for(&app),
            directx: DirectX::Auto,
            logging: snap.state.settings.logging,
            utc_offset: 0,
        })
    }
    /// Opens a Wine tool such as `regedit`, `winecfg`, `uninstaller`, `taskmgr` or `cmd`.
    pub fn launch_tool(self: &Arc<Self>, title: &str, env_id: &str, argv: &[&str]) -> Result<()> {
        let s = self.snapshot().state.settings;
        self.start(Launch {
            title: title.into(),
            app_id: None,
            env_id: env_id.into(),
            argv: argv.iter().map(|a| a.to_string()).collect(),
            dir: None,
            config: s.run,
            directx: DirectX::Auto,
            logging: s.logging,
            utc_offset: 0,
        })
    }
    fn start(self: &Arc<Self>, mut l: Launch) -> Result<()> {
        let snap = self.snapshot();
        if !snap.ready {
            return invalid("Windows support is not set up yet");
        }
        if snap.job.is_some_and(|j| !j.done) {
            return invalid("Please wait until the current task finishes");
        }
        if self.session().is_some_and(|s| s.phase() != Phase::Ended) {
            return invalid("Another app is still running");
        }
        let Some(env) = snap.state.env(&l.env_id).cloned() else { return invalid("The environment of this app is missing") };
        let (phone, off) = {
            let i = self.inner.lock().unwrap();
            (i.phone.clone(), i.utc_offset)
        };
        l.utc_offset = off;
        l.directx = environment::resolve_directx(l.config.directx, snap.device.turnip());
        environment::create(&self.paths, &self.assets, &env.id)?;
        install::select_box64(&self.paths, &self.assets, &snap.state.settings.box64)?;
        if l.directx != DirectX::Gdi && !self.paths.rootfs().join("usr/lib/libvulkan_freedreno.so").is_file() {
            install::apply_component(&self.paths, &self.assets, "turnip", install::TURNIP_VERSION, &self.paths.rootfs())?;
        }
        let marker = environment::apply_directx(&self.paths, &self.assets, &env, l.directx)?;
        environment::link_drives(&self.paths, &env.id, phone.as_deref())?;
        environment::apply_registry(&self.paths, &env.id, &l.config, l.directx)?;
        self.apply_windows_version(&env)?;
        // Decoration must not keep a program from starting, but a failure is not hidden.
        if let Err(e) = window_look::apply(&self.paths, &env.id, snap.state.settings.modern_windows) {
            self.update(|s| s.log(now(), false, format!("Window appearance was not changed: {e}")));
        }
        let before = environment::programs(&self.paths, &env.id);
        let (app_id, title) = (l.app_id.clone(), l.title.clone());
        self.update(|s| {
            if let (Some(m), Some(e)) = (marker, s.envs.iter_mut().find(|e| e.id == env.id)) {
                e.directx_installed = m;
            }
            if let Some(a) = app_id.as_deref().and_then(|i| s.app_mut(i)) {
                (a.last_run, a.runs, a.last_error) = (now(), a.runs + 1, None);
            }
            s.log(now(), true, format!("Started {title}"));
        });
        let (a, b) = (self.clone(), self.clone());
        let env_id = env.id.clone();
        let s = Session::start(&self.paths, l, self.audio.clone(), Arc::new(move || a.touch()), Box::new(move |s| b.ended(s, &env_id, before)))?;
        self.inner.lock().unwrap().session = Some(s);
        self.touch();
        Ok(())
    }
    /// Turns "Modern Window Appearance" on or off and returns what to tell the user. While something
    /// runs only the setting is stored; the registry follows before the next program starts.
    pub fn set_modern_windows(&self, on: bool) -> Result<&'static str> {
        let snap = self.snapshot();
        let busy = snap.job.is_some_and(|j| !j.done) || self.session().is_some_and(|s| s.phase() != Phase::Ended) || !process::list(&self.paths.rootfs()).is_empty();
        if busy {
            self.update(|s| s.settings.modern_windows = on);
            return Ok("This applies when the next Windows app starts");
        }
        let mut looks = vec![];
        for e in &snap.state.envs {
            match window_look::apply(&self.paths, &e.id, on) {
                Ok(l) => looks.push(l),
                Err(err) => {
                    // Not on in one environment and off in another.
                    if on {
                        snap.state.envs.iter().for_each(|e| drop(window_look::apply(&self.paths, &e.id, false)));
                    }
                    return Err(err);
                }
            }
        }
        self.update(|s| s.settings.modern_windows = on);
        Ok(match on {
            false => "Windows apps use the original look again",
            true if looks.contains(&Look::KeptCustom) => "Modern look is on. Your own window colors or sizes were kept",
            true if looks.contains(&Look::Later) || looks.is_empty() => "Modern look is on. A new environment shows it from its second start",
            true => "Windows apps have the modern look from the next start",
        })
    }
    fn apply_windows_version(&self, env: &Environment) -> Result<()> {
        let mut u = winos_core::registry::RegFile::open(&self.paths.prefix(&env.id).join("user.reg"))?;
        u.set_str("Software\\Wine", "Version", env.windows.wine_name());
        u.save()
    }
    fn ended(self: &Arc<Self>, s: &Session, env_id: &str, before: environment::Programs) {
        let title = s.launch.title.clone();
        let new = environment::new_programs(&self.paths, env_id, &before);
        s.installed.store(!new.is_empty(), Ordering::Relaxed);
        let ok = s.ok();
        let reason = (!ok).then(|| {
            let host = s.launch.argv.first().and_then(|p| environment::host_path(&self.paths, env_id, p));
            failure(s, &host.and_then(|h| pe::inspect(&h).ok()).unwrap_or_default(), s.launch.directx != DirectX::Gdi)
        });
        *s.failure.lock().unwrap() = reason.clone();
        self.update(|st| {
            let msg = reason.as_ref().map(|r| format!("{title} did not start. {r}"));
            if let Some(a) = s.launch.app_id.as_deref().and_then(|i| st.app_mut(i)) {
                a.last_error = msg.clone();
            }
            st.log(now(), ok, msg.unwrap_or(format!("Closed {title}")));
        });
        if !new.is_empty() {
            let mut i = self.inner.lock().unwrap();
            i.job =
                Some(Job { title: "Installation finished".into(), detail: String::new(), progress: 1.0, done: true, error: None, outcome: Outcome::Installed(new, env_id.into()) });
        }
        self.refresh_storage();
    }
    pub fn clear_session(&self) {
        let mut i = self.inner.lock().unwrap();
        i.session.take_if(|s| s.phase() == Phase::Ended);
        drop(i);
        self.touch();
    }

    // ---- environments ----------------------------------------------------
    pub fn create_env(self: &Arc<Self>, name: &str) -> Result<()> {
        let name = name.trim().to_string();
        if name.is_empty() {
            return invalid("Enter a name");
        }
        self.job("Creating environment", move |me, _, pr| {
            pr(0.2, "Copying Windows files");
            let id = make_id(&name, |c| me.paths.env(c).exists() || me.inner.lock().unwrap().state.env(c).is_some());
            environment::create(&me.paths, &me.assets, &id)?;
            me.update(|s| {
                s.envs.push(Environment { id, name: name.clone(), created: now(), ..Environment::default() });
                s.log(now(), true, format!("Created environment {name}"));
            });
            Ok(Outcome::None)
        })
    }
    /// Deletes an environment with all programs in it. The interface asks for confirmation first.
    pub fn delete_env(self: &Arc<Self>, id: &str) -> Result<()> {
        let id = id.to_string();
        if id == DEFAULT_ENV {
            return invalid("The main environment can be reset, but not deleted");
        }
        self.job("Deleting environment", move |me, _, pr| {
            pr(0.3, "Deleting files");
            environment::delete(&me.paths, &id)?;
            me.update(|s| {
                s.envs.retain(|e| e.id != id);
                s.apps.retain(|a| a.env_id != id);
                s.log(now(), true, "Deleted an environment");
            });
            Ok(Outcome::None)
        })
    }
    /// Returns an environment to its first state. Programs on drive C: are removed.
    pub fn reset_env(self: &Arc<Self>, id: &str) -> Result<()> {
        let id = id.to_string();
        self.job("Resetting environment", move |me, _, pr| {
            pr(0.2, "Deleting files");
            if me.paths.env(&id).exists() {
                environment::delete(&me.paths, &id)?;
            }
            pr(0.5, "Copying Windows files");
            environment::create(&me.paths, &me.assets, &id)?;
            me.update(|s| {
                s.apps.retain(|a| a.env_id != id || !a.path.to_lowercase().starts_with("c:"));
                s.envs.iter_mut().filter(|e| e.id == id).for_each(|e| e.directx_installed.clear());
                s.log(now(), true, "Reset an environment");
            });
            Ok(Outcome::None)
        })
    }
    pub fn backup_env(self: &Arc<Self>, id: &str) -> Result<()> {
        let id = id.to_string();
        self.job("Creating backup", move |me, cancel, pr| {
            let dir = me.paths.env(&id);
            if !dir.is_dir() {
                return invalid("Start an app in this environment once before backing it up");
            }
            pr(0.1, "Compressing files. This can take several minutes");
            std::fs::create_dir_all(me.paths.backups()).ctx("Could not create the backup folder")?;
            let meta = {
                let i = me.inner.lock().unwrap();
                let apps: Vec<_> = i.state.apps.iter().filter(|a| a.env_id == id).cloned().collect();
                serde_json::to_vec_pretty(&(i.state.env(&id), apps)).unwrap_or_default()
            };
            std::fs::write(dir.join("winos-env.json"), meta).ctx("Could not write the backup")?;
            let to = me.paths.backups().join(format!("{id}-{}.tar.gz", now()));
            archive::backup_dir(&dir, &to, cancel)?;
            me.update(|s| s.log(now(), true, "Created a backup"));
            Ok(Outcome::File(to))
        })
    }
    /// Restores a backup as a new environment, so nothing existing is overwritten.
    pub fn restore_env(self: &Arc<Self>, f: File) -> Result<()> {
        self.job("Restoring backup", move |me, cancel, pr| {
            pr(0.2, "Unpacking files");
            let id = make_id("restored", |c| me.paths.env(c).exists() || me.inner.lock().unwrap().state.env(c).is_some());
            let tmp = me.paths.envs().join(".restore");
            let _ = std::fs::remove_dir_all(&tmp);
            let r =
                archive::restore_backup(f, &tmp, cancel).and_then(|_| if tmp.join("prefix/system.reg").is_file() { Ok(()) } else { invalid("This file is not a WinOS backup") });
            if let Err(e) = r {
                let _ = std::fs::remove_dir_all(&tmp);
                return Err(e);
            }
            let (env, apps): (Option<Environment>, Vec<App>) = std::fs::read(tmp.join("winos-env.json")).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default();
            std::fs::rename(&tmp, me.paths.env(&id)).ctx("Could not finish restoring")?;
            me.update(|s| {
                let old = env.unwrap_or_default();
                let name = if old.name.is_empty() { "Restored".into() } else { format!("{} (restored)", old.name) };
                s.envs.push(Environment { id: id.clone(), name, created: now(), ..old });
                for mut a in apps {
                    a.id = make_id(&a.name, |c| s.app(c).is_some());
                    a.env_id = id.clone();
                    s.apps.push(a);
                }
                s.log(now(), true, "Restored a backup");
            });
            Ok(Outcome::None)
        })
    }
    pub fn export_registry(self: &Arc<Self>, id: &str, key: &str) -> Result<()> {
        let (id, key) = (id.to_string(), key.to_string());
        self.job("Exporting registry", move |me, _, _| {
            let to = free_name(&me.paths.shared(), "registry.reg");
            let win = environment::windows_path(&me.paths, &id, &to).unwrap_or_default();
            session::run_tool(&me.paths, &id, &["reg", "export", &key, &win], Duration::from_secs(90))?;
            Ok(Outcome::File(to))
        })
    }

    // ---- files -----------------------------------------------------------
    /// Deletes one imported file, folder or backup.
    pub fn delete_file(self: &Arc<Self>, f: &Path) -> Result<()> {
        if !is_inside(&self.paths.shared(), f) && !is_inside(&self.paths.backups(), f) {
            return invalid("WinOS only deletes imported files and backups here");
        }
        let m = f.symlink_metadata().ctx("The file is gone")?;
        if m.is_dir() { std::fs::remove_dir_all(f) } else { std::fs::remove_file(f) }.ctx("Could not delete the file")?;
        self.refresh_storage();
        Ok(())
    }
    /// Removes logs and shader caches. Programs, documents and settings are kept.
    pub fn clean_caches(self: &Arc<Self>) -> u64 {
        let mut dirs = vec![self.paths.logs()];
        for e in std::fs::read_dir(self.paths.envs()).into_iter().flatten().flatten() {
            dirs.push(e.path().join("home/.cache"));
        }
        let mut n = 0;
        for d in dirs {
            let size = dir_size(&d);
            if std::fs::remove_dir_all(&d).is_ok() {
                n += size;
                let _ = std::fs::create_dir_all(&d);
            }
        }
        self.refresh_storage();
        n
    }
    /// Text report for bug reports. Contains no file names from the user's storage.
    pub fn report(&self) -> String {
        let s = self.snapshot();
        let d = &s.device;
        let mut o = format!(
            "WinOS {}\nDevice: {} (Android {})\nCPU: {} x{} {}\nMemory: {} MB, page size {}\nGPU: {} (Turnip: {})\nRuntime: {} Wine {} Box64 {}\nMissing files: {:?}\nEnvironments: {}  Apps: {}\n",
            env!("CARGO_PKG_VERSION"), d.model, d.android, d.cpu, d.cores, d.arch, d.memory_mb, d.page_size,
            if d.gpu.is_empty() { "unknown" } else { &d.gpu }, d.turnip(),
            if s.ready { "installed" } else { "not installed" }, install::WINE_VERSION, s.state.settings.box64,
            if s.ready { self.verify_runtime() } else { vec![] }, s.state.envs.len(), s.state.apps.len(),
        );
        o += &match &s.state.start_check {
            Some(c) => format!("Start test: [{}] {} {}\n", c.time, if c.ok { "ok" } else { "FAIL" }, c.text),
            None => "Start test: not run\n".into(),
        };
        for a in s.state.activity.iter().take(15) {
            o += &format!("[{}] {} {}\n", a.time, if a.ok { "ok  " } else { "FAIL" }, a.text);
        }
        if let Ok(c) = std::fs::read_to_string(self.paths.logs().join("crash.log")) {
            o += &format!("\nLast crash of WinOS:\n{c}");
        }
        if let Ok(l) = std::fs::read(self.paths.logs().join("last-run.log")) {
            o += "\nLast run:\n";
            o += &String::from_utf8_lossy(&l[l.len().saturating_sub(12_000)..]);
        }
        o
    }
}

/// One or two sentences on why a session ended without a window.
fn failure(s: &Session, p: &pe::PeInfo, three_d: bool) -> String {
    let log = s.log_tail();
    let f = crate::diagnose::Facts { log: &log, code: s.exit_code(), signal: s.exit_signal(), imports: &p.imports, dotnet: p.dotnet, three_d };
    crate::diagnose::explain(&f).unwrap_or_else(|| format!("It closed before showing a window, and Wine gave no reason (code {}).", s.exit_code().unwrap_or(-1)))
}

/// Unpacks a ZIP below `dir` and returns its programs, most likely main program first.
fn unzip(file: &Path, dir: &Path, cancel: &AtomicBool) -> Result<Vec<PathBuf>> {
    const BAD: &str = "This ZIP file is damaged or uses an unsupported format";
    let mut z = zip::ZipArchive::new(File::open(file).ctx(BAD)?).map_err(|_| Error::Invalid(BAD.into()))?;
    let mut total = 0u64;
    let mut programs = vec![];
    for i in 0..z.len() {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let mut e = z.by_index(i).map_err(|_| Error::Invalid(BAD.into()))?;
        // `enclosed_name` rejects absolute paths and `..`.
        let Some(rel) = e.enclosed_name() else { return invalid("This ZIP file contains unsafe paths") };
        let to = dir.join(&rel);
        if e.is_dir() {
            std::fs::create_dir_all(&to).ctx("Could not unpack")?;
            continue;
        }
        total += e.size();
        if total > 40 << 30 {
            return invalid("This ZIP file is too large");
        }
        if let Some(p) = to.parent() {
            std::fs::create_dir_all(p).ctx("Could not unpack")?;
        }
        let mut f = File::create(&to).ctx("Could not unpack")?;
        std::io::copy(&mut e, &mut f).ctx(BAD)?;
        if to.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe")) {
            programs.push(to);
        }
    }
    let side = ["unins", "crash", "redist", "helper", "update", "dxsetup", "vc_"];
    programs.sort_by_key(|p| {
        let n = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        (side.iter().any(|s| n.contains(s)), p.components().count(), std::cmp::Reverse(std::fs::metadata(p).map_or(0, |m| m.len())))
    });
    Ok(programs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::NullOutput;
    use std::io::Write;
    fn service(n: &str) -> Arc<Service> {
        let d = std::env::temp_dir().join(format!("winos-svc-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        Service::new(d.clone(), Assets::dir(d.join("none")), Arc::new(NullOutput), Device::default())
    }
    fn wait(s: &Service) -> Job {
        for _ in 0..200 {
            if let Some(j) = s.take_job() {
                return j;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("job did not finish");
    }
    fn end(s: Arc<Service>) {
        std::thread::sleep(Duration::from_millis(30));
        std::fs::remove_dir_all(&s.paths.files).unwrap();
    }
    #[test]
    fn launching_without_runtime_or_file_explains_why() {
        let s = service("nort");
        let id = s.add_app(&Draft { name: "Ghost".into(), path: "C:\\ghost.exe".into(), env_id: "main".into(), ..Draft::default() }).unwrap();
        assert!(s.launch(&id).unwrap_err().to_string().contains("missing"));
        assert!(s.launch_tool("Registry", "main", &["regedit"]).unwrap_err().to_string().contains("not set up"));
        assert!(s.session().is_none());
        end(s);
    }
    #[test]
    fn failed_runtime_install_is_reported_and_not_marked_ready() {
        let s = service("inst");
        s.install_runtime().unwrap();
        let j = wait(&s);
        assert!(j.error.unwrap().contains("Missing runtime file"));
        assert!(!s.snapshot().ready);
        assert!(!s.snapshot().state.activity[0].ok);
        end(s);
    }
    #[test]
    fn library_survives_restart_and_removal_keeps_files() {
        let s = service("lib");
        std::fs::create_dir_all(s.paths.shared()).unwrap();
        std::fs::write(s.paths.shared().join("a.exe"), b"x").unwrap();
        let id = s.add_app(&Draft { name: "A".into(), path: "D:\\a.exe".into(), env_id: "main".into(), ..Draft::default() }).unwrap();
        let again = Service::new(s.paths.files.clone(), Assets::dir("/none"), Arc::new(NullOutput), Device::default());
        let a = again.snapshot().state.app(&id).cloned().unwrap();
        assert!(again.app_exists(&a));
        again.remove_app(&id);
        assert!(again.snapshot().state.apps.is_empty());
        assert!(s.paths.shared().join("a.exe").exists());
        end(s);
    }
    #[test]
    fn delete_refuses_paths_outside_user_files() {
        let s = service("del");
        std::fs::create_dir_all(s.paths.shared()).unwrap();
        std::fs::write(s.paths.shared().join("x"), b"").unwrap();
        assert!(s.delete_file(&s.paths.shared().join("../winos.json")).is_err());
        assert!(s.delete_file(&s.paths.shared()).is_err());
        s.delete_file(&s.paths.shared().join("x")).unwrap();
        end(s);
    }
    #[test]
    fn zip_import_finds_the_main_program_and_blocks_escapes() {
        let s = service("zip");
        std::fs::create_dir_all(&s.paths.files).unwrap();
        let make = |name: &str, entry: &str| {
            let p = s.paths.files.join(name);
            let mut z = zip::ZipWriter::new(File::create(&p).unwrap());
            let o = zip::write::SimpleFileOptions::default();
            for (n, len) in [(entry, 50), ("App/unins000.exe", 90)] {
                z.start_file(n, o).unwrap();
                z.write_all(&vec![0; len]).unwrap();
            }
            z.finish().unwrap();
            p
        };
        let ok = make("ok.zip", "App/game.exe");
        let v = unzip(&ok, &s.paths.shared().join("ok"), &AtomicBool::new(false)).unwrap();
        assert!(v[0].ends_with("App/game.exe"));
        let bad = make("bad.zip", "../../evil.exe");
        assert!(unzip(&bad, &s.paths.shared().join("bad"), &AtomicBool::new(false)).is_err());
        end(s);
    }
    #[test]
    fn modern_windows_follow_the_setting_in_every_environment() {
        const REG: &str = "WINE REGISTRY Version 2\n\n[Control Panel\\\\Colors] 1\n\"ActiveTitle\"=\"50 150 250\"\n\n[Software\\\\Microsoft\\\\Windows\\\\CurrentVersion\\\\ThemeManager] 1\n\"LoadedBefore\"=\"1\"\n\"ThemeActive\"=\"1\"\n";
        let s = service("look");
        assert!(!s.snapshot().state.settings.modern_windows, "off by default");
        s.update(|st| st.envs.push(Environment { id: "two".into(), name: "Two".into(), ..Environment::default() }));
        let reg = |id: &str| s.paths.prefix(id).join("user.reg");
        let ids: Vec<String> = s.snapshot().state.envs.iter().map(|e| e.id.clone()).collect();
        assert!(ids.len() > 1);
        for id in &ids {
            std::fs::create_dir_all(s.paths.prefix(id)).unwrap();
            std::fs::write(reg(id), REG).unwrap();
        }
        let read = |id: &String| std::fs::read_to_string(reg(id)).unwrap();
        s.set_modern_windows(true).unwrap();
        assert!(s.snapshot().state.settings.modern_windows && ids.iter().all(|i| read(i).contains("\"ActiveTitle\"=\"245 245 245\"")));
        s.set_modern_windows(false).unwrap();
        assert!(!s.snapshot().state.settings.modern_windows && ids.iter().all(|i| read(i) == REG));
        // A failure in one environment leaves none of them changed and the setting off.
        std::fs::write(reg("two"), "not a registry").unwrap();
        assert!(s.set_modern_windows(true).is_err());
        assert!(!s.snapshot().state.settings.modern_windows);
        assert_eq!(read(&DEFAULT_ENV.to_string()), REG);
        end(s);
    }
    #[test]
    fn state_of_0_3_0_loads_with_the_new_setting_off() {
        let old = r#"{"schema":1,"settings":{"theme":"dark","list_view":true,"box64":"0.4.4"},"apps":[],"envs":[]}"#;
        let st: State = serde_json::from_str(old).unwrap();
        assert!(st.settings.list_view && st.settings.theme == Theme::Dark && !st.settings.modern_windows);
    }
}
