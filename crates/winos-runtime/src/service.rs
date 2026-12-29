//! The only entry point the interface uses. Slow work runs as one background job at a time.
use crate::audio::Output;
use crate::install::{self, Component};
use crate::probe::{Device, Graphics, Vulkan};
use crate::session::{self, Launch, Phase, Session};
use crate::window_look::{self, Look};
use crate::{environment, process, reset, vkbridge};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use winos_core::assets::Assets;
use winos_core::backup;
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
    /// A finished and checked backup, and what it does not contain.
    Backup(PathBuf, Option<String>),
}
#[derive(Clone, Debug)]
pub struct Job {
    pub title: String,
    pub detail: String,
    pub progress: f32,
    pub done: bool,
    /// Cancelling still has an effect. Turned off once a task can no longer be undone.
    pub can_cancel: bool,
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
    /// Title of the program whose start is being prepared in the background.
    starting: Option<String>,
    /// Pixels of the phone's screen, as the interface reports them. Zero until it does.
    display: (i32, i32),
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
    #[cfg(test)]
    fake_free: Mutex<Option<u64>>,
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
    pub fn new(files: PathBuf, assets: Assets, audio: Arc<dyn Output>, mut device: Device) -> Arc<Self> {
        let paths = Paths::new(files);
        let _ = std::fs::create_dir_all(&paths.files);
        if device.vulkan.is_none() {
            device.vulkan = vkbridge::probe_guarded(&paths.files.join("vulkan-probe")).map(|t| Vulkan::parse(&t));
        }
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
                starting: None,
                display: (0, 0),
                phone: None,
                utc_offset: 0,
            }),
            assets,
            store,
            audio,
            cancel: Mutex::new(Arc::new(AtomicBool::new(false))),
            rev: AtomicU64::new(1),
            #[cfg(test)]
            fake_free: Mutex::default(),
            paths,
        });
        // A crash or a killed app can leave guest processes behind.
        process::finish(&s.paths.rootfs(), Duration::ZERO);
        s.recover();
        s.refresh_storage();
        s
    }
    /// Completes or undoes a reset, restore or backup during which WinOS was stopped.
    fn recover(&self) {
        let known: Vec<String> = self.snapshot().state.envs.into_iter().map(|e| e.id).collect();
        let (resets, problems) = reset::recover(&self.paths, &known);
        for (id, keep) in resets {
            match self.finish_reset(&id, keep) {
                Ok(()) => self.update(|s| s.log(now(), true, "Finished an interrupted reset")),
                Err(e) => self.update(|s| s.log(now(), false, format!("Interrupted reset: {e}"))),
            }
        }
        problems.into_iter().for_each(|t| self.update(|s| s.log(now(), false, t)));
        let p = self.paths.clone();
        let _ = std::thread::Builder::new().name("winos-trash".into()).spawn(move || reset::empty_trash(&p));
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
    /// Pixel size of the phone's screen, used for the Native desktop size.
    pub fn set_display(&self, w: i32, h: i32) {
        self.inner.lock().unwrap().display = (w, h);
    }
    pub fn display(&self) -> (i32, i32) {
        self.inner.lock().unwrap().display
    }
    /// Whether a program is being prepared to start.
    pub fn starting(&self) -> bool {
        self.inner.lock().unwrap().starting.is_some()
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
        if let Err(e) = self.try_update(f) {
            eprintln!("state: {e}");
        }
    }
    /// Like [`Self::update`], for callers that must know whether the change is on the disk.
    fn try_update(&self, f: impl FnOnce(&mut State)) -> Result<()> {
        let mut i = self.inner.lock().unwrap();
        f(&mut i.state);
        i.state.normalize();
        let r = self.store.save(&i.state);
        drop(i);
        self.touch();
        r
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
            if i.starting.is_some() {
                return invalid("Please wait until the current task finishes");
            }
            if i.session.as_ref().is_some_and(|s| s.phase() != Phase::Ended) {
                return invalid("Close the running app first");
            }
            i.job = Some(Job { title: title.into(), detail: String::new(), progress: 0.0, done: false, can_cancel: true, error: None, outcome: Outcome::None });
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
                        if j.detail != text && !cancel.load(Ordering::Relaxed) {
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
                        (j.done, j.can_cancel, j.error, j.outcome, j.progress) = (true, false, error, outcome, 1.0);
                    }
                }
                me.refresh_storage();
                me.touch();
            })
            .ctx("Could not start the task")?;
        Ok(())
    }
    pub fn cancel_job(&self) {
        {
            let mut i = self.inner.lock().unwrap();
            let Some(j) = i.job.as_mut().filter(|j| !j.done && j.can_cancel) else { return };
            (j.can_cancel, j.detail) = (false, "Stopping. Nothing is changed".into());
            self.cancel.lock().unwrap().store(true, Ordering::Relaxed);
        }
        self.touch();
    }
    /// The point after which the current task runs to its end. Fails when it was cancelled before.
    fn no_return(&self, cancel: &AtomicBool) -> Result<()> {
        {
            let mut i = self.inner.lock().unwrap();
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            if let Some(j) = &mut i.job {
                j.can_cancel = false;
            }
        }
        self.touch();
        Ok(())
    }
    /// Free bytes for WinOS. Tests can pretend that the disk is full.
    fn free(&self) -> u64 {
        #[cfg(test)]
        if let Some(n) = *self.fake_free.lock().unwrap() {
            return n;
        }
        disk_space(&self.paths.files).map_or(u64::MAX, |d| d.0)
    }
    fn need(&self, bytes: u64) -> Result<()> {
        let free = self.free();
        if free < bytes {
            return Err(Error::NoSpace { need_mb: bytes.div_ceil(1 << 20), free_mb: free >> 20 });
        }
        Ok(())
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
            graphics: Graphics::Software,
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
            failure(&s, &pe::PeInfo::default(), None, false)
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
        if dotnet_core(file) {
            d.warning = Some(crate::diagnose::DOTNET_CORE.into());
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
            graphics: Graphics::Software,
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
            graphics: Graphics::Software,
            logging: s.logging,
            utc_offset: 0,
        })
    }
    /// Checks what can be checked at once, then prepares and starts the program in the background,
    /// so the screen answers the tap straight away.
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
        (l.config.width, l.config.height) = l.config.desktop_size(self.display());
        l.graphics = snap.device.graphics();
        l.directx = environment::resolve_directx(l.config.directx, l.graphics);
        if !snap.device.zink() {
            l.config.opengl = OpenGl::Software;
        }
        // A missing runtime file is reported at once. Building a new environment happens in the background.
        if !self.paths.prefix(&env.id).join("system.reg").is_file() {
            self.assets.open("runtime/prefix.tzst").map(|_| ())?;
        }
        // Claimed before the thread starts, so a second tap cannot start a second program.
        {
            let mut i = self.inner.lock().unwrap();
            if i.starting.is_some() {
                return invalid("Another app is still starting");
            }
            i.starting = Some(l.title.clone());
        }
        let (me, box64, modern) = (self.clone(), snap.state.settings.box64.clone(), snap.state.settings.modern_windows);
        let title = l.title.clone();
        let app_id = l.app_id.clone();
        let spawned = std::thread::Builder::new().name("winos-start".into()).spawn(move || {
            let r = me.start_now(l, &env, phone.as_deref(), &box64, modern);
            me.inner.lock().unwrap().starting = None;
            if let Err(e) = &r {
                let msg = e.to_string();
                me.update(|s| {
                    if let Some(a) = app_id.as_deref().and_then(|i| s.app_mut(i)) {
                        a.last_error = Some(msg.clone());
                    }
                    s.log(now(), false, format!("Could not start {title}: {msg}"));
                });
            }
            me.touch();
        });
        if let Err(e) = spawned {
            self.inner.lock().unwrap().starting = None;
            return Err(winos_core::Error::Io("Could not start a background task".into(), e));
        }
        self.touch();
        Ok(())
    }
    /// The work a start needs. Runs in its own thread, never on the screen's thread.
    fn start_now(self: &Arc<Self>, l: Launch, env: &Environment, phone: Option<&Path>, box64: &str, modern: bool) -> Result<()> {
        let phone = phone.map(Path::to_path_buf);
        environment::create(&self.paths, &self.assets, &env.id)?;
        install::select_box64(&self.paths, &self.assets, box64)?;
        let vulkan = !matches!(l.directx, DirectX::Gdi | DirectX::WineGl) || l.config.opengl == OpenGl::Zink;
        if !self.paths.rootfs().join(install::MESA_MARK).is_file() {
            install::apply_component(&self.paths, &self.assets, "mesa", install::MESA_VERSION, &self.paths.rootfs())?;
        }
        let driver = match l.graphics {
            Graphics::Turnip if vulkan => Some(("turnip", install::TURNIP_VERSION, "usr/lib/libvulkan_freedreno.so")),
            Graphics::Bridge if vulkan => Some(("vkbridge", install::VKBRIDGE_VERSION, "usr/lib/libvulkan_winos_bridge.so")),
            _ => None,
        };
        if let Some((kind, version, file)) = driver {
            if !self.paths.rootfs().join(file).is_file() {
                install::apply_component(&self.paths, &self.assets, kind, version, &self.paths.rootfs())?;
            }
        }
        let marker = environment::apply_directx(&self.paths, &self.assets, env, l.directx)?;
        environment::link_drives(&self.paths, &env.id, phone.as_deref())?;
        environment::apply_registry(&self.paths, &env.id, &l.config, l.directx)?;
        self.apply_windows_version(env)?;
        // Decoration must not keep a program from starting, but a failure is not hidden.
        if let Err(e) = window_look::apply(&self.paths, &env.id, modern) {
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
        Ok(())
    }
    /// Turns "Modern Window Appearance" on or off and returns what to tell the user. While something
    /// runs only the setting is stored; the registry follows before the next program starts.
    pub fn set_modern_windows(&self, on: bool) -> Result<&'static str> {
        let snap = self.snapshot();
        let busy = snap.job.is_some_and(|j| !j.done)
            || self.session().is_some_and(|s| s.phase() != Phase::Ended)
            || self.inner.lock().unwrap().starting.is_some()
            || !process::list(&self.paths.rootfs()).is_empty();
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
            let info = host.as_deref().and_then(|h| pe::inspect(h).ok()).unwrap_or_default();
            failure(s, &info, host.as_deref(), self.snapshot().device.graphics() != Graphics::Software)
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
            i.job = Some(Job {
                title: "Installation finished".into(),
                detail: String::new(),
                progress: 1.0,
                done: true,
                can_cancel: false,
                error: None,
                outcome: Outcome::Installed(new, env_id.into()),
            });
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
        self.job("Creating environment", move |me, cancel, pr| {
            pr(0.2, "Copying Windows files");
            let id = make_id(&name, |c| me.paths.env(c).exists() || me.inner.lock().unwrap().state.env(c).is_some());
            environment::create_or_stop(&me.paths, &me.assets, &id, cancel, &|| me.no_return(cancel))?;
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
        self.job("Deleting environment", move |me, cancel, pr| {
            me.no_return(cancel)?; // Half an environment is of no use.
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
    /// What a reset of this environment deletes and keeps.
    pub fn reset_plan(&self, id: &str) -> reset::Plan {
        reset::plan(&self.paths, id)
    }
    /// Gives an environment fresh Windows files. Installed programs, the registry and Windows settings go.
    /// With `keep`, everything else on drive C: stays; without it, drive C: is emptied. The interface
    /// shows both lists and asks first.
    pub fn reset_env(self: &Arc<Self>, id: &str, keep: bool) -> Result<()> {
        /// A new environment, with some room to spare.
        const NEED: u64 = 450 << 20;
        let id = id.to_string();
        self.job("Resetting environment", move |me, cancel, pr| {
            let mut run = || {
                if me.snapshot().state.env(&id).is_none() {
                    return invalid("Environment not found");
                }
                me.need(NEED)?;
                pr(0.2, "Preparing new Windows files. The old ones are still in place");
                reset::run(&me.paths, &me.assets, &id, keep, cancel, &|| me.no_return(cancel))
            };
            if let Err(e) = run() {
                // Before the swap the old environment is untouched; after it, the next start goes on.
                return if reset::unfinished(&me.paths, &id) { Err(e) } else { invalid(format!("{e}. The environment was not changed")) };
            }
            me.finish_reset(&id, keep)?;
            me.update(|s| s.log(now(), true, if keep { "Reset an environment and kept personal files" } else { "Reset an environment and erased drive C:" }));
            Ok(Outcome::None)
        })
    }
    /// Takes programs that are gone out of the library, then deletes the old files.
    fn finish_reset(&self, id: &str, keep: bool) -> Result<()> {
        self.try_update(|s| {
            s.apps.retain(|a| a.env_id != id || !reset::leaves_library(&a.path, keep));
            // Direct3D files are installed again at the next start.
            s.envs.iter_mut().filter(|e| e.id == id).for_each(|e| e.directx_installed.clear());
        })?;
        reset::settle(&self.paths, id)
    }
    /// Saves an environment to a file. It counts as saved only after it was read back and compared.
    pub fn backup_env(self: &Arc<Self>, id: &str) -> Result<()> {
        let id = id.to_string();
        self.job("Creating backup", move |me, cancel, pr| {
            let dir = me.paths.env(&id);
            if !dir.is_dir() {
                return invalid("Start an app in this environment once before backing it up");
            }
            if reset::unfinished(&me.paths, &id) {
                return invalid("The last reset of this environment is not finished. Close WinOS completely and open it again");
            }
            std::fs::create_dir_all(me.paths.backups()).ctx("Could not create the backup folder")?;
            let meta = {
                let i = me.inner.lock().unwrap();
                let apps: Vec<_> = i.state.apps.iter().filter(|a| a.env_id == id).cloned().collect();
                serde_json::to_vec_pretty(&(i.state.env(&id), apps)).map_err(std::io::Error::other).ctx("Could not write the backup")?
            };
            let to = (now()..).map(|t| me.paths.backups().join(format!("{id}-{t}.tar.gz"))).find(|p| !p.exists()).unwrap();
            let text = |p: f32| if p < 0.7 { "Saving files. This can take several minutes" } else { "Checking the backup" };
            let s = backup::create(&dir, &to, &[(backup::META, &meta)], cancel, &|| me.no_return(cancel), &mut |p| pr(p, text(p)))
                .map_err(|e| Error::Invalid(format!("{e}. No backup was saved")))?;
            let note = (!s.left_out.is_empty()).then(|| {
                let more = if s.left_out.len() > 10 { format!("\nand {} more", s.left_out.len() - 10) } else { String::new() };
                format!("The backup is complete except for these entries, which lead out of the environment:\n\n{}{more}", s.left_out[..s.left_out.len().min(10)].join("\n"))
            });
            me.update(|st| {
                st.log(
                    now(),
                    note.is_none(),
                    format!("Created and checked a backup of {} files{}", s.files, if note.is_some() { ", not everything could be included" } else { "" }),
                )
            });
            Ok(Outcome::Backup(to, note))
        })
    }
    /// Restores a backup as a new environment, so nothing existing is overwritten. The file is read
    /// completely before anything is written.
    pub fn restore_env(self: &Arc<Self>, f: File) -> Result<()> {
        self.job("Restoring backup", move |me, cancel, pr| {
            let r = me.restore(f, cancel, pr);
            if r.is_err() {
                let _ = reset::discard(&me.paths, &me.paths.envs().join(".restore"));
            }
            let _ = std::fs::remove_file(me.paths.envs().join(".incoming"));
            r.map_err(|e| Error::Invalid(format!("{e}. Your environments were not changed, and the backup file is still there")))
        })
    }
    fn restore(&self, mut f: File, cancel: &AtomicBool, pr: install::Progress) -> Result<Outcome> {
        use std::io::Seek;
        /// Block size on disk, for each file, and room for the rest of the phone.
        const EXTRA: (u64, u64) = (4096, 64 << 20);
        let (tmp, incoming) = (self.paths.envs().join(".restore"), self.paths.envs().join(".incoming"));
        std::fs::create_dir_all(self.paths.envs()).ctx("Could not prepare the restore")?;
        reset::discard(&self.paths, &tmp)?;
        if f.rewind().is_err() {
            // Some cloud apps hand over a stream that can be read only once.
            copy_limited(&mut f, &incoming, cancel, &mut |_| pr(0.0, "Getting the backup"))?;
            f = File::open(&incoming).ctx("Could not open the backup")?;
        }
        let sum = backup::verify(f.try_clone().ctx("Could not open the backup")?, cancel, &mut |p| pr(p * 0.4, "Checking the backup"))?;
        self.need(sum.data + sum.files * EXTRA.0 + EXTRA.1)?;
        f.rewind().ctx("Could not read the backup")?;
        backup::extract(f, &tmp, cancel, &mut |p| pr(0.4 + p * 0.58, "Restoring files"))?;
        if !tmp.join("prefix/system.reg").is_file() {
            return invalid("This file is not a WinOS backup");
        }
        let meta = std::fs::read(tmp.join(backup::META)).ok();
        let (env, apps): (Option<Environment>, Vec<App>) = meta.and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default();
        let _ = std::fs::remove_file(tmp.join(reset::MARK));
        std::fs::write(tmp.join(reset::RESTORING), "").ctx("Could not finish restoring")?;
        // SAFETY: no arguments. The files must be on the disk before the library names them.
        unsafe { libc::sync() };
        self.no_return(cancel)?;
        let id = make_id("restored", |c| self.paths.env(c).exists() || self.snapshot().state.env(c).is_some());
        std::fs::rename(&tmp, self.paths.env(&id)).ctx("Could not finish restoring")?;
        let from_old = sum.old;
        let saved = self.try_update(|s| {
            let old = env.unwrap_or_default();
            let name = if old.name.is_empty() { "Restored".into() } else { format!("{} (restored)", old.name) };
            s.envs.push(Environment { id: id.clone(), name, created: now(), ..old });
            for mut a in apps {
                a.id = make_id(&a.name, |c| s.app(c).is_some());
                a.env_id = id.clone();
                s.apps.push(a);
            }
            s.log(now(), true, if from_old { "Restored a backup of an older version, which has no list of checksums" } else { "Restored a backup" });
        });
        if let Err(e) = saved {
            // The library on the disk does not know it, so it must not stay.
            self.update(|s| {
                s.envs.retain(|e| e.id != id);
                s.apps.retain(|a| a.env_id != id);
            });
            let _ = reset::discard(&self.paths, &self.paths.env(&id));
            return Err(e);
        }
        let _ = std::fs::remove_file(self.paths.env(&id).join(reset::RESTORING));
        Ok(Outcome::None)
    }
    pub fn export_registry(self: &Arc<Self>, id: &str, key: &str) -> Result<()> {
        let (id, key) = (id.to_string(), key.to_string());
        self.job("Exporting registry", move |me, cancel, _| {
            me.no_return(cancel)?;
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
            "WinOS {}\nDevice: {} (Android {})\nCPU: {} x{} {}\nMemory: {} MB, page size {}\nGPU: {} (3D: {})\nVulkan: {}\nRuntime: {} Wine {} Box64 {}\nMissing files: {:?}\nEnvironments: {}  Apps: {}\n",
            env!("CARGO_PKG_VERSION"), d.model, d.android, d.cpu, d.cores, d.arch, d.memory_mb, d.page_size,
            if d.gpu.is_empty() { "unknown" } else { &d.gpu },
            match d.graphics() {
                Graphics::Turnip => "bundled Turnip driver",
                Graphics::Bridge => "phone's Vulkan driver through the bridge",
                Graphics::Software => "processor only",
            },
            d.vulkan.as_ref().map_or_else(|| "not checked".into(), |v| match &v.error {
                Some(e) => e.clone(),
                None => format!("{} ({}) {}.{}, BC textures {}, geometry shader {}{}", v.name, v.driver, v.api.0, v.api.1, v.bc_textures, v.geometry_shader,
                    v.unusable().map_or(String::new(), |why| format!(" - not used: {why}"))),
            }),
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

/// .NET 5 and newer programs are started by a native file with a settings file beside it.
fn dotnet_core(exe: &Path) -> bool {
    exe.with_extension("runtimeconfig.json").is_file()
}

/// One or two sentences on why a session ended without a window.
fn failure(s: &Session, p: &pe::PeInfo, host: Option<&Path>, three_d: bool) -> String {
    let log = s.log_tail();
    let f = crate::diagnose::Facts {
        log: &log,
        code: s.exit_code(),
        signal: s.exit_signal(),
        imports: &p.imports,
        dotnet: p.dotnet,
        dotnet_core: host.is_some_and(dotnet_core),
        three_d,
    };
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
        for _ in 0..3000 {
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
    fn a_start_is_prepared_in_the_background_and_reports_its_failure() {
        // Ready only when the runtime version is recorded before the service is created.
        let first = with_windows("bgstart");
        let dir = first.paths.files.clone();
        std::fs::create_dir_all(first.paths.rootfs()).unwrap();
        std::fs::write(first.paths.rootfs().join(".winos-version"), install::RUNTIME_VERSION).unwrap();
        let s = Service::new(dir.clone(), Assets::dir(dir.join("assets")), Arc::new(NullOutput), Device::default());
        drop(first);
        let id = s.add_app(&Draft { name: "Ghost".into(), path: "C:\\ghost.exe".into(), env_id: "main".into(), ..Draft::default() }).unwrap();
        put(c(&s, "main", "ghost.exe"), "x");
        // Returns before Box64 is installed: the start continues in its own thread.
        s.launch(&id).unwrap();
        for _ in 0..500 {
            if !s.starting() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!s.starting(), "the background start did not finish");
        assert!(s.session().is_none());
        let snap = s.snapshot();
        assert!(snap.state.app(&id).unwrap().last_error.is_some());
        assert!(snap.state.activity.iter().any(|a| !a.ok && a.text.contains("Could not start Ghost")));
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
    fn tzst(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut b = tar::Builder::new(vec![]);
        for (n, d) in files {
            let mut h = tar::Header::new_gnu();
            h.set_size(d.len() as u64);
            h.set_mode(0o644);
            b.append_data(&mut h, n, *d).unwrap();
        }
        ruzstd::encoding::compress_to_vec(&b.into_inner().unwrap()[..], ruzstd::encoding::CompressionLevel::Uncompressed)
    }
    /// A service that can really create environments, from a small stand-in for the Windows files.
    fn with_windows(n: &str) -> Arc<Service> {
        with_large_windows(n, b"stock")
    }
    /// Its kernel32.dll has these contents: a large one makes a task long enough to be stopped.
    fn with_large_windows(n: &str, dll: &[u8]) -> Arc<Service> {
        const REG: &[u8] = b"WINE REGISTRY Version 2\n\n[Software\\\\New] 1\n\"A\"=\"1\"\n";
        let d = std::env::temp_dir().join(format!("winos-svc-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let a = d.join("assets/runtime");
        std::fs::create_dir_all(&a).unwrap();
        let c = ".wine/drive_c";
        let names: Vec<String> =
            ["windows/system32/kernel32.dll", "Program Files/Common Files/x", "users/xuser/Documents/desktop.ini"].iter().map(|f| format!("{c}/{f}")).collect();
        let mut files: Vec<(&str, &[u8])> = vec![(".wine/system.reg", REG), (".wine/user.reg", REG)];
        files.extend(names.iter().map(|n| (n.as_str(), if n.ends_with("dll") { dll } else { b"stock" })));
        std::fs::write(a.join("prefix.tzst"), tzst(&files)).unwrap();
        std::fs::write(a.join("fonts.tzst"), tzst(&[("f.ttf", b"font")])).unwrap();
        std::fs::write(a.join("common_dlls.json"), "{}").unwrap();
        let s = Service::new(d.clone(), Assets::dir(d.join("assets")), Arc::new(NullOutput), Device::default());
        environment::create(&s.paths, &s.assets, "main").unwrap();
        s
    }
    fn c(s: &Service, id: &str, f: &str) -> PathBuf {
        s.paths.prefix(id).join("drive_c").join(f)
    }
    fn put(p: PathBuf, t: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, t).unwrap();
    }
    const MINE: [&str; 5] = ["users/xuser/Documents/thesis.txt", "users/xuser/AppData/Roaming/Game/save.dat", "users/xuser/song.wav", "Projects/one/main.c", "loose file.txt"];
    const GONE: [&str; 4] = ["Program Files/App/app.exe", "ProgramData/App/data", "windows/extra.dll", "users/xuser/AppData/Roaming/Microsoft/Windows/Start Menu/App.lnk"];
    /// Personal files, an installed program and library entries for both.
    fn lived_in(s: &Service) {
        MINE.iter().chain(&GONE).for_each(|f| put(c(s, "main", f), f));
        put(c(s, "main", "users/xuser/Documents/desktop.ini"), "changed by me");
        put(s.paths.shared().join("d.exe"), "x");
        for (n, p) in [("Gone", "C:\\Program Files\\App\\app.exe"), ("Portable", "C:\\Projects\\one\\main.c"), ("OnD", "D:\\d.exe")] {
            s.add_app(&Draft { name: n.into(), path: p.into(), env_id: "main".into(), ..Draft::default() }).unwrap();
        }
        s.update(|st| st.envs[0].directx_installed = "Dxvk2-1".into());
    }
    fn names(s: &Service) -> Vec<String> {
        s.snapshot().state.apps.iter().map(|a| a.name.clone()).collect()
    }
    fn hidden(s: &Service) -> Vec<String> {
        std::fs::read_dir(s.paths.envs()).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).filter(|n| n.starts_with('.')).collect()
    }
    /// Every file of an environment with its size and a hash of its contents.
    fn all(d: &Path) -> std::collections::BTreeMap<PathBuf, (usize, u64)> {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut o = std::collections::BTreeMap::new();
        for e in std::fs::read_dir(d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                o.extend(all(&p));
            } else {
                let (data, mut h) = (std::fs::read(&p).unwrap(), DefaultHasher::new());
                data.hash(&mut h);
                o.insert(p, (data.len(), h.finish()));
            }
        }
        o
    }
    fn again(s: &Service) -> Arc<Service> {
        Service::new(s.paths.files.clone(), Assets::dir(s.paths.files.join("assets")), Arc::new(NullOutput), Device::default())
    }
    #[test]
    fn reset_can_keep_personal_files() {
        let s = with_windows("keep");
        lived_in(&s);
        let plan = s.reset_plan("main");
        let list = |v: &[reset::Part]| v.iter().map(|p| p.name.clone()).collect::<Vec<_>>();
        assert_eq!(list(&plan.programs), ["C:\\Program Files\\App", "C:\\ProgramData\\App"]);
        assert_eq!(list(&plan.personal), ["C:\\Projects", "C:\\loose file.txt", "C:\\users\\xuser\\AppData", "C:\\users\\xuser\\Documents", "C:\\users\\xuser\\song.wav"]);
        s.reset_env("main", true).unwrap();
        assert_eq!(wait(&s).error, None);
        MINE.iter().for_each(|f| assert_eq!(std::fs::read_to_string(c(&s, "main", f)).unwrap(), *f));
        assert_eq!(std::fs::read_to_string(c(&s, "main", "users/xuser/Documents/desktop.ini")).unwrap(), "changed by me");
        GONE.iter().for_each(|f| assert!(!c(&s, "main", f).exists(), "{f}"));
        assert_eq!(names(&s), ["Portable", "OnD"]);
        assert!(s.snapshot().state.envs[0].directx_installed.is_empty() && hidden(&s).is_empty() && !reset::unfinished(&s.paths, "main"));
        end(s);
    }
    #[test]
    fn reset_can_erase_drive_c_but_never_drive_d() {
        let s = with_windows("erase");
        lived_in(&s);
        s.reset_env("main", false).unwrap();
        assert_eq!(wait(&s).error, None);
        MINE.iter().chain(&GONE).for_each(|f| assert!(!c(&s, "main", f).exists(), "{f}"));
        assert!(c(&s, "main", "windows/system32/kernel32.dll").exists() && s.paths.shared().join("d.exe").exists());
        assert_eq!(names(&s), ["OnD"]);
        assert!(hidden(&s).is_empty());
        end(s);
    }
    #[test]
    fn a_reset_that_fails_or_is_cancelled_changes_nothing() {
        let s = with_windows("rfail");
        lived_in(&s);
        let before = (all(&s.paths.env("main")), names(&s));
        let same = |what: &str, want: &str| {
            let e = wait(&s).error.unwrap_or_else(|| panic!("{what} succeeded"));
            assert!(e.contains(want) && e.contains("The environment was not changed"), "{what}: {e}");
            assert_eq!((all(&s.paths.env("main")), names(&s)), before, "{what}");
            assert!(hidden(&s).is_empty(), "{what}: {:?}", hidden(&s));
        };
        for keep in [true, false] {
            *s.fake_free.lock().unwrap() = Some(100 << 20);
            s.reset_env("main", keep).unwrap();
            same("full disk", "Not enough storage");
            *s.fake_free.lock().unwrap() = None;
            let f = s.paths.files.join("assets/runtime/fonts.tzst");
            let fonts = std::fs::read(&f).unwrap();
            std::fs::write(&f, &fonts[..20]).unwrap();
            s.reset_env("main", keep).unwrap();
            same("damaged Windows files", "damaged");
            std::fs::write(&f, fonts).unwrap();
            // The last moment at which a reset can be cancelled.
            let r = reset::run(&s.paths, &s.assets, "main", keep, &AtomicBool::new(false), &|| Err(Error::Cancelled));
            assert!(matches!(r, Err(Error::Cancelled)));
            let r = reset::run(&s.paths, &s.assets, "main", keep, &AtomicBool::new(true), &|| panic!("went on after it was cancelled"));
            assert!(matches!(r, Err(Error::Cancelled)));
            assert_eq!(all(&s.paths.env("main")), before.0);
            assert!(hidden(&s).is_empty());
        }
        end(s);
    }
    /// WinOS is killed at each step of a reset and opened again.
    #[test]
    fn an_interrupted_reset_is_undone_or_finished_at_the_next_start() {
        // While the new environment was built: the old one stays.
        let s = with_windows("int1");
        lived_in(&s);
        let before = all(&s.paths.env("main"));
        put(s.paths.envs().join(".new-main/prefix/system.reg"), "half");
        drop(again(&s));
        assert_eq!(all(&s.paths.env("main")), before);
        // Between the two renames: the old one comes back.
        std::fs::rename(s.paths.env("main"), s.paths.envs().join(".old-main")).unwrap();
        let t = again(&s);
        assert_eq!(all(&s.paths.env("main")), before);
        assert_eq!(names(&t), ["Gone", "Portable", "OnD"]);
        end(s);
        // After the swap, with some files moved already: it is finished, for both kinds.
        for keep in [true, false] {
            let s = with_windows(if keep { "int2" } else { "int3" });
            lived_in(&s);
            reset::run(&s.paths, &s.assets, "main", keep, &AtomicBool::new(false), &|| Ok(())).unwrap();
            if keep {
                // Put one back, as if the last move had not happened.
                put(s.paths.envs().join(".old-main/prefix/drive_c/Projects/two/b.c"), "b");
            }
            assert!(reset::unfinished(&s.paths, "main") && s.paths.envs().join(".old-main").exists());
            assert!(s.backup_env("main").is_ok() && wait(&s).error.unwrap().contains("not finished"));
            assert!(s.reset_env("main", false).is_ok() && wait(&s).error.unwrap().contains("not finished"));
            let t = again(&s);
            MINE.iter().for_each(|f| assert_eq!(c(&s, "main", f).exists(), keep, "{f}"));
            assert_eq!(c(&s, "main", "Projects/two/b.c").exists(), keep);
            assert_eq!(names(&t), if keep { vec!["Portable", "OnD"] } else { vec!["OnD"] });
            assert!(!reset::unfinished(&s.paths, "main") && !s.paths.envs().join(".old-main").exists());
            end(s);
        }
    }
    fn backup_of(s: &Arc<Service>) -> PathBuf {
        s.backup_env("main").unwrap();
        let j = wait(s);
        let Outcome::Backup(f, None) = j.outcome else { panic!("{:?} {:?}", j.error, j.outcome) };
        f
    }
    fn restore(s: &Arc<Service>, f: &Path) -> Option<String> {
        s.restore_env(File::open(f).unwrap()).unwrap();
        wait(s).error
    }
    #[test]
    fn backup_and_restore_keep_every_file_and_never_replace_anything() {
        let s = with_windows("bak");
        lived_in(&s);
        let before = all(&s.paths.env("main"));
        let f = backup_of(&s);
        assert_eq!(all(&s.paths.env("main")), before, "a backup writes nothing into the environment");
        for id in ["restored", "restored-2"] {
            assert_eq!(restore(&s, &f), None);
            let mut got = all(&s.paths.env(id));
            assert!(got.remove(&s.paths.env(id).join(backup::META)).is_some());
            let rel = |m: &std::collections::BTreeMap<PathBuf, (usize, u64)>, id: &str| {
                m.iter().map(|(k, v)| (k.strip_prefix(s.paths.env(id)).unwrap().to_path_buf(), *v)).collect::<Vec<_>>()
            };
            assert_eq!(rel(&got, id), rel(&before, "main"));
            assert_eq!(all(&s.paths.env("main")), before);
        }
        let st = s.snapshot().state;
        assert_eq!((st.envs.len(), st.apps.len()), (3, 9));
        assert_eq!(st.envs[1].name, "Main (restored)");
        assert!(hidden(&s).is_empty() && f.exists());
        end(s);
    }
    #[test]
    fn a_restore_that_cannot_work_changes_nothing() {
        let s = with_windows("rbad");
        lived_in(&s);
        let f = backup_of(&s);
        let before = (all(&s.paths.envs()), s.snapshot().state.envs, names(&s));
        let refuse = |f: &Path, want: &str| {
            let e = restore(&s, f).expect(want);
            assert!(e.contains(want) && e.contains("were not changed"), "{e}");
            assert_eq!((all(&s.paths.envs()), s.snapshot().state.envs, names(&s)), before, "{want}");
            assert!(hidden(&s).is_empty());
        };
        let good = std::fs::read(&f).unwrap();
        let bad = s.paths.files.join("bad");
        std::fs::write(&bad, &good[..good.len() / 2]).unwrap();
        refuse(&bad, "damaged or incomplete");
        std::fs::write(&bad, "text").unwrap();
        refuse(&bad, "damaged or incomplete");
        std::fs::create_dir_all(s.paths.files.join("other")).unwrap();
        let other = s.paths.files.join("other.tar.gz");
        backup::create(&s.paths.files.join("other"), &other, &[], &AtomicBool::new(false), &|| Ok(()), &mut |_| {}).unwrap();
        refuse(&other, "not a WinOS backup");
        *s.fake_free.lock().unwrap() = Some(10 << 20);
        refuse(&f, "Not enough storage");
        *s.fake_free.lock().unwrap() = None;
        assert_eq!(restore(&s, &f), None, "the same backup works once there is room");
        end(s);
    }
    #[test]
    fn a_library_that_cannot_be_saved_undoes_the_restore() {
        let s = with_windows("rsave");
        let f = backup_of(&s);
        // The temporary name of the library is taken by a folder, so saving fails.
        let block = s.paths.state().with_extension("json.new");
        std::fs::create_dir(&block).unwrap();
        assert!(restore(&s, &f).is_some());
        assert!(s.snapshot().state.envs.len() == 1 && !s.paths.env("restored").exists());
        std::fs::remove_dir(block).unwrap();
        end(s);
    }
    #[test]
    fn an_interrupted_restore_or_backup_is_cleaned_up() {
        let s = with_windows("rint");
        lived_in(&s);
        let f = backup_of(&s);
        assert_eq!(restore(&s, &f), None);
        let before = all(&s.paths.env("main"));
        put(s.paths.envs().join(".restore/prefix/system.reg"), "half");
        put(s.paths.backups().join("main-1.tar.part"), "half");
        // Renamed, but WinOS stopped before the library was saved.
        put(s.paths.env("restored-2").join(reset::RESTORING), "");
        // The library was saved, only the mark is left.
        put(s.paths.env("restored").join(reset::RESTORING), "");
        drop(again(&s));
        std::thread::sleep(Duration::from_millis(200));
        assert!(!s.paths.env("restored-2").exists() && s.paths.prefix("restored").join("system.reg").exists());
        assert!(!s.paths.env("restored").join(reset::RESTORING).exists() && hidden(&s).is_empty());
        assert_eq!(std::fs::read_dir(s.paths.backups()).unwrap().count(), 1);
        assert_eq!(all(&s.paths.env("main")), before);
        end(s);
    }
    /// Cancels through the same call as the button, at many moments of every task.
    #[test]
    fn cancel_works_during_backup_restore_reset_and_creation() {
        let big: Vec<u8> = (0..24_000_000u32).map(|i| (i.wrapping_mul(2654435761) >> 13) as u8).collect();
        let s = with_large_windows("cancel", &big);
        lived_in(&s);
        std::fs::write(c(&s, "main", "Projects/big.bin"), big).unwrap();
        let f = backup_of(&s);
        let mut stopped = [0; 4];
        for (n, count) in stopped.iter_mut().enumerate() {
            let before = all(&s.paths.envs());
            for ms in [0, 0, 1, 3, 8, 15, 30, 60, 90] {
                match n {
                    0 => s.backup_env("main"),
                    1 => s.restore_env(File::open(&f).unwrap()),
                    2 => s.reset_env("main", true),
                    _ => s.create_env("Extra"),
                }
                .unwrap();
                std::thread::sleep(Duration::from_millis(ms));
                s.cancel_job();
                let accepted = s.snapshot().job.unwrap().detail.starts_with("Stopping");
                let j = wait(&s);
                match j.error {
                    Some(e) => {
                        assert!(e.contains("Cancelled"), "{e}");
                        *count += 1;
                        assert_eq!(all(&s.paths.envs()), before, "task {n} after {ms} ms");
                        assert_eq!(std::fs::read_dir(s.paths.backups()).unwrap().count(), 1);
                        assert!(hidden(&s).is_empty());
                    }
                    None => {
                        assert!(!accepted, "task {n} accepted Cancel after {ms} ms, but went on");
                        break; // It was faster than the button.
                    }
                }
            }
            // Leave the starting point for the next task.
            for e in s.snapshot().state.envs.iter().filter(|e| e.id != "main") {
                s.delete_env(&e.id).unwrap();
                assert_eq!(wait(&s).error, None);
            }
            for b in std::fs::read_dir(s.paths.backups()).unwrap().map(|e| e.unwrap().path()).filter(|p| *p != f) {
                std::fs::remove_file(b).unwrap();
            }
        }
        assert!(stopped.iter().all(|n| *n > 0), "{stopped:?}");
        end(s);
    }
    /// Presses Cancel at the moment the finished file appears.
    #[test]
    fn a_backup_that_exists_can_no_longer_be_cancelled() {
        let s = with_windows("lastcancel");
        for n in 1..=40 {
            s.backup_env("main").unwrap();
            let done = || std::fs::read_dir(s.paths.backups()).is_ok_and(|d| d.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "gz")).count() == n);
            while !done() {
                std::hint::spin_loop();
            }
            s.cancel_job();
            let text = s.snapshot().job.unwrap().detail;
            assert!(!text.starts_with("Stopping"), "says that it stops, but backup {n} is saved");
            assert_eq!(wait(&s).error, None);
        }
        end(s);
    }
    #[test]
    fn a_task_past_its_last_step_cannot_be_cancelled() {
        let s = service("late");
        s.job("Late", |me, cancel, _| {
            me.no_return(cancel)?;
            me.cancel_job();
            assert!(!cancel.load(Ordering::Relaxed));
            Ok(Outcome::None)
        })
        .unwrap();
        assert_eq!(wait(&s).error, None);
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
