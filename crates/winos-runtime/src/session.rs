//! One running Windows app: display, sound, controllers and the guest process.
use crate::audio::{self, AudioStats, Output};
use crate::gamepad::Gamepads;
use crate::probe::Graphics;
use crate::vkbridge::Bridge;
use crate::{environment, process};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use winos_core::model::*;
use winos_core::paths::Paths;
use winos_core::{IoContext, Result};
use winos_xserver::XServer;

const LOG_LIMIT: u64 = 4 << 20;
const TAIL: usize = 24 << 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Starting,
    Running,
    Closing,
    Ended,
}
#[derive(Clone, Debug)]
pub struct Launch {
    pub title: String,
    pub app_id: Option<String>,
    pub env_id: String,
    /// Program and arguments for `wine`.
    pub argv: Vec<String>,
    pub dir: Option<PathBuf>,
    pub config: RunConfig,
    pub directx: DirectX,
    pub graphics: Graphics,
    pub logging: bool,
    pub utc_offset: i32,
}

/// Splits user-entered arguments, honouring double quotes.
pub fn split_args(s: &str) -> Vec<String> {
    let (mut out, mut cur, mut quoted, mut any) = (vec![], String::new(), false, false);
    for c in s.chars() {
        match c {
            '"' => (quoted, any) = (!quoted, true),
            c if c.is_whitespace() && !quoted => {
                if any || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            c => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Builds a `box64 <program>` command with the complete guest environment.
#[allow(clippy::too_many_arguments)]
pub fn guest_command(p: &Paths, env_id: &str, program: &str, c: &RunConfig, directx: DirectX, graphics: Graphics, logging: bool, utc_offset: i32) -> Command {
    let root = p.rootfs();
    let r = |s: &str| root.join(s).into_os_string();
    let home = p.env(env_id).join("home");
    let mut cmd = Command::new(r("usr/local/bin/box64"));
    // The Android process environment (preloads, class paths) must not leak into the guest.
    cmd.env_clear();
    cmd.arg(r(&format!("opt/wine/bin/{program}")));
    let mut path = r("opt/wine/bin");
    for d in ["usr/local/bin", "usr/bin"] {
        path.push(":");
        path.push(r(d));
    }
    let (h, m) = (utc_offset.abs() / 3600, utc_offset.abs() / 60 % 60);
    // POSIX inverts the sign: UTC+9 is written "-9".
    let sign = if utc_offset >= 0 { ('+', '-') } else { ('-', '+') };
    cmd.env("HOME", &home).env("USER", "xuser").env("TMPDIR", r("tmp")).env("DISPLAY", ":0").env("PATH", path);
    cmd.env("LC_ALL", "en_US.UTF-8").env("TZ", format!("<{}{h:02}{m:02}>{}{h}:{m:02}", sign.0, sign.1));
    cmd.env("LD_LIBRARY_PATH", r("usr/lib")).env("BOX64_LD_LIBRARY_PATH", r("lib/x86_64-linux-gnu"));
    cmd.env("ANDROID_SYSVSHM_SERVER", p.shm_socket()).env("WINEPREFIX", p.prefix(env_id));
    // Errors are always recorded: with "-all" a program that cannot start leaves no reason behind.
    cmd.env("WINEDEBUG", "fixme-all").env("WINEESYNC", if c.esync { "1" } else { "0" });
    if c.audio {
        cmd.env("ANDROID_ALSA_SERVER", p.audio_socket()).env("ANDROID_ASERVER_USE_SHM", "true");
    }
    cmd.env("BOX64_NOBANNER", if logging { "0" } else { "1" }).env("BOX64_LOG", if logging { "1" } else { "0" });
    cmd.env("BOX64_DYNAREC", "1").env("BOX64_DYNACACHE", "0").env("BOX64_DYNAREC_NOHOSTEXT", "lrcpc2").env("BOX64_RCFILE", r("etc/config.box64rc"));
    cmd.envs(c.cpu.env().iter().copied());
    // OpenGL: Mesa draws on the processor unless Zink was chosen (only offered with a Vulkan driver).
    let zink = c.opengl == OpenGl::Zink;
    cmd.env("GALLIUM_DRIVER", if zink { "zink" } else { "llvmpipe" });
    cmd.env("MESA_SHADER_CACHE_DIR", home.join(".cache")).env("MESA_SHADER_CACHE_MAX_SIZE", "512MB");
    let vulkan = !matches!(directx, DirectX::Gdi | DirectX::WineGl);
    if vulkan || zink {
        if graphics == Graphics::Bridge {
            cmd.env("VK_ICD_FILENAMES", r("usr/share/vulkan/icd.d/winos_bridge_icd.aarch64.json"));
            cmd.env("WINOS_VK_SOCKET", p.vulkan_socket());
            if zink {
                // Phone drivers lack a few features Mesa insists on before it offers OpenGL 3.
                cmd.env("MESA_GL_VERSION_OVERRIDE", "3.3").env("ZINK_CONTEXT_THREADED", "1");
                // Test computers only: Mesa refuses a processor Vulkan driver unless told otherwise.
                if std::env::var("WINOS_VK_SOFTWARE").as_deref() == Ok("1") {
                    cmd.env("LIBGL_ALWAYS_SOFTWARE", "true");
                }
            }
        } else {
            cmd.env("VK_ICD_FILENAMES", r("usr/share/vulkan/icd.d/freedreno_icd.aarch64.json"));
            cmd.env("TU_DEBUG", "noconform,deck_emu");
        }
        cmd.env("MESA_NO_ERROR", "1").env("MESA_VK_WSI_PRESENT_MODE", "mailbox");
    }
    match directx {
        DirectX::Gdi => {
            cmd.env("WINE_D3D_CONFIG", "renderer=gdi");
        }
        DirectX::WineGl => {
            cmd.env("WINE_D3D_CONFIG", "renderer=gl");
        }
        d => {
            cmd.env("DXVK_LOG_LEVEL", if logging { "warn" } else { "none" }).env("DXVK_LOG_PATH", "none");
            if d == DirectX::WineD3D {
                cmd.env("WINE_D3D_CONFIG", "renderer=vulkan");
            }
        }
    }
    cmd.envs(c.env.iter().filter(|(k, _)| valid_env_name(k)));
    cmd
}

struct Log {
    tail: VecDeque<u8>,
}

pub struct Session {
    pub launch: Launch,
    pub x: Arc<XServer>,
    pub pads: Option<Gamepads>,
    pub audio: Arc<AudioStats>,
    /// Kept while the programs run; stopping it ends their access to the graphics chip.
    _bridge: Option<Bridge>,
    paths: Paths,
    phase: Mutex<Phase>,
    pub started: Instant,
    /// Set once a window appeared; tells a clean exit from a failed start.
    pub had_window: AtomicBool,
    pub installed: AtomicBool,
    /// Why it did not start, once that is known.
    pub failure: Mutex<Option<String>>,
    log: Arc<Mutex<Log>>,
    stop: Arc<AtomicBool>,
    exit: Mutex<Option<std::process::ExitStatus>>,
}

fn pump(mut from: impl Read + Send + 'static, log: Arc<Mutex<Log>>, mut file: Option<std::fs::File>) {
    let _ = std::thread::Builder::new().name("winos-log".into()).spawn(move || {
        let (mut b, mut total) = ([0u8; 8192], 0u64);
        while let Ok(n) = from.read(&mut b) {
            if n == 0 {
                break;
            }
            total += n as u64;
            if total > LOG_LIMIT {
                file = None;
            }
            if let Some(f) = &mut file {
                let _ = f.write_all(&b[..n]);
            }
            let mut l = log.lock().unwrap();
            l.tail.extend(&b[..n]);
            let extra = l.tail.len().saturating_sub(TAIL);
            l.tail.drain(..extra);
        }
    });
}

impl Session {
    /// Starts everything. `on_end` runs on a background thread after the guest is gone.
    pub fn start(p: &Paths, launch: Launch, out: Arc<dyn Output>, on_change: Arc<dyn Fn() + Send + Sync>, on_end: Box<dyn FnOnce(&Session) + Send>) -> Result<Arc<Session>> {
        process::finish(&p.rootfs(), Duration::ZERO);
        clear_tmp(p)?;
        crate::patches::apply(p)?;
        std::fs::create_dir_all(p.logs()).ctx("Could not create the log folder")?;
        let c = &launch.config;
        let x = Arc::new(XServer::start(&p.x_socket(), &p.shm_socket(), c.width, c.height).ctx("Could not start the display")?);
        let stop = Arc::new(AtomicBool::new(false));
        let stats = Arc::new(AudioStats::default());
        if c.audio {
            audio::spawn(&p.audio_socket(), out, c.audio_latency_ms, stats.clone(), stop.clone()).ctx("Could not start sound")?;
        }
        let needs_vulkan = !matches!(launch.directx, DirectX::Gdi | DirectX::WineGl) || c.opengl == OpenGl::Zink;
        let bridge = (launch.graphics == Graphics::Bridge && needs_vulkan)
            .then(|| {
                let socket = p.vulkan_socket();
                std::fs::create_dir_all(socket.parent().unwrap_or(&socket)).ctx("Could not create the graphics folder")?;
                Bridge::start(&socket, &p.rootfs().join("tmp"), x.clone())
            })
            .transpose()?;
        let mut cmd = guest_command(p, &launch.env_id, "wine", c, launch.directx, launch.graphics, launch.logging, launch.utc_offset);
        cmd.args(["explorer", &format!("/desktop=winos,{}x{}", c.width, c.height)]).args(&launch.argv);
        cmd.current_dir(launch.dir.clone().unwrap_or_else(|| p.prefix(&launch.env_id).join("drive_c")));
        cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        // The first start of an environment tells Windows programs that .NET Framework is present.
        let prep = dotnet_setup(p, &launch);
        let (mut child, next) = match prep {
            Some(mut first) => (first.spawn().ctx("Could not start Box64")?, Some(cmd)),
            None => (cmd.spawn().ctx("Could not start Box64")?, None),
        };
        let log = Arc::new(Mutex::new(Log { tail: VecDeque::new() }));
        let mut file = std::fs::File::create(p.logs().join("last-run.log")).ok();
        if let Some(f) = &mut file {
            let _ = writeln!(f, "WinOS: {} {:?} env={} directx={:?} cpu={:?}", launch.title, launch.argv, launch.env_id, launch.directx, c.cpu);
        }
        let next_log = next.is_some().then(|| file.as_ref().and_then(|f| f.try_clone().ok())).flatten();
        record(&mut child, &log, file);
        let s = Arc::new(Session {
            launch,
            x,
            pads: Gamepads::start().ok(),
            audio: stats,
            _bridge: bridge,
            paths: p.clone(),
            phase: Mutex::new(Phase::Starting),
            started: Instant::now(),
            had_window: AtomicBool::new(false),
            installed: AtomicBool::new(false),
            failure: Mutex::new(None),
            log,
            stop,
            exit: Mutex::new(None),
        });
        let me = s.clone();
        std::thread::Builder::new().name("winos-watch".into()).spawn(move || me.watch(child, next.map(|n| (n, next_log)), on_change, on_end)).ctx("Could not start the app")?;
        Ok(s)
    }
    fn watch(&self, mut child: Child, next: Option<(Command, Option<std::fs::File>)>, on_change: Arc<dyn Fn() + Send + Sync>, on_end: Box<dyn FnOnce(&Session) + Send>) {
        let mut ready = None;
        if let Some((mut cmd, file)) = next {
            let done = child.wait();
            process::finish(&self.paths.rootfs(), Duration::from_secs(6));
            if done.as_ref().is_ok_and(|s| s.success()) {
                let _ = std::fs::write(dotnet_mark(&self.paths, &self.launch.env_id), crate::install::MONO_VERSION);
            }
            // Closed while preparing: the program is not started.
            if self.phase() != Phase::Closing {
                match cmd.spawn() {
                    Ok(mut c) => {
                        record(&mut c, &self.log, file);
                        child = c;
                    }
                    Err(e) => *self.failure.lock().unwrap() = Some(format!("Could not start Box64: {e}")),
                }
            } else {
                ready = done.ok();
            }
        }
        let mut windows = vec![];
        let status = loop {
            if let Some(s) = ready {
                break s;
            }
            if let Ok(Some(s)) = child.try_wait() {
                break s;
            }
            let now = self.x.windows();
            if now != windows {
                if !now.is_empty() && !self.had_window.swap(true, Ordering::Relaxed) {
                    self.set_phase(Phase::Running);
                }
                windows = now;
                on_change();
            }
            std::thread::sleep(Duration::from_millis(60));
        };
        // wineserver writes the registry shortly after the last program ends.
        process::finish(&self.paths.rootfs(), Duration::from_secs(6));
        self.stop.store(true, Ordering::Relaxed);
        *self.exit.lock().unwrap() = Some(status);
        on_end(self);
        self.set_phase(Phase::Ended);
        on_change();
    }
    fn set_phase(&self, p: Phase) {
        *self.phase.lock().unwrap() = p;
    }
    pub fn phase(&self) -> Phase {
        *self.phase.lock().unwrap()
    }
    /// Whether the run did something useful: it showed a window or installed a program.
    pub fn ok(&self) -> bool {
        self.had_window.load(Ordering::Relaxed) || self.installed.load(Ordering::Relaxed)
    }
    pub fn exit_code(&self) -> Option<i32> {
        self.exit.lock().unwrap().and_then(|s| s.code())
    }
    pub fn exit_signal(&self) -> Option<i32> {
        use std::os::unix::process::ExitStatusExt;
        self.exit.lock().unwrap().and_then(|s| s.signal())
    }
    pub fn log_tail(&self) -> String {
        let l = self.log.lock().unwrap();
        String::from_utf8_lossy(&l.tail.iter().copied().collect::<Vec<u8>>()).into_owned()
    }
    /// Asks Wine to end the session. Programs left after a few seconds are stopped.
    pub fn close(&self) {
        {
            let mut p = self.phase.lock().unwrap();
            if matches!(*p, Phase::Closing | Phase::Ended) {
                return;
            }
            *p = Phase::Closing;
        }
        process::suspend_all(&self.paths.rootfs(), false);
        let l = &self.launch;
        let mut cmd = guest_command(&self.paths, &l.env_id, "wineserver", &l.config, DirectX::Gdi, Graphics::Software, false, 0);
        cmd.arg("-k").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let root = self.paths.rootfs();
        let _ = std::thread::Builder::new().name("winos-close".into()).spawn(move || {
            if let Ok(mut c) = cmd.spawn() {
                let end = Instant::now() + Duration::from_secs(5);
                while Instant::now() < end && !matches!(c.try_wait(), Ok(Some(_)) | Err(_)) {
                    std::thread::sleep(Duration::from_millis(50));
                }
                let _ = c.kill();
                let _ = c.wait();
            }
            process::finish(&root, Duration::from_secs(3));
        });
    }
    pub fn suspend(&self, v: bool) {
        if !matches!(self.phase(), Phase::Ended | Phase::Closing) {
            process::suspend_all(&self.paths.rootfs(), v);
        }
    }
    pub fn processes(&self) -> Vec<process::Proc> {
        process::list(&self.paths.rootfs())
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
fn record(child: &mut Child, log: &Arc<Mutex<Log>>, file: Option<std::fs::File>) {
    if let Some(s) = child.stdout.take() {
        pump(s, log.clone(), file.as_ref().and_then(|f| f.try_clone().ok()));
    }
    if let Some(s) = child.stderr.take() {
        pump(s, log.clone(), file);
    }
}
/// Kept inside the prefix, so a reset environment is registered again.
fn dotnet_mark(p: &Paths, env_id: &str) -> std::path::PathBuf {
    p.prefix(env_id).join(".winos-dotnet")
}
/// The command that registers Wine Mono in an environment, when that was not done yet.
fn dotnet_setup(p: &Paths, l: &Launch) -> Option<Command> {
    let msi = format!("opt/wine/share/wine/mono/wine-mono-{}/support/winemono-support.msi", crate::install::MONO_VERSION);
    let done = std::fs::read_to_string(dotnet_mark(p, &l.env_id)).is_ok_and(|v| v == crate::install::MONO_VERSION);
    if done || !p.rootfs().join(&msi).is_file() {
        return None;
    }
    let mut cmd = guest_command(p, &l.env_id, "wine", &l.config, DirectX::Gdi, Graphics::Software, l.logging, l.utc_offset);
    cmd.args(["msiexec", "/i", &format!("Z:\\{}", msi.replace('/', "\\")), "/qn"]);
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    Some(cmd)
}
fn clear_tmp(p: &Paths) -> Result<()> {
    let t = p.tmp();
    if t.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        std::fs::remove_dir_all(&t).ctx("Could not clear temporary files")?;
    }
    // The guest libc keeps POSIX shared memory in tmp/shm; Wine's esync needs it.
    std::fs::create_dir_all(t.join("shm")).ctx("Could not create the temporary folder")
}

/// Runs a short command without a window, for example `reg import`.
pub fn run_tool(p: &Paths, env_id: &str, argv: &[&str], timeout: Duration) -> Result<String> {
    process::finish(&p.rootfs(), Duration::ZERO);
    clear_tmp(p)?;
    let x = XServer::start(&p.x_socket(), &p.shm_socket(), 800, 600).ctx("Could not start the display")?;
    environment::link_drives(p, env_id, None)?;
    let c = RunConfig { audio: false, ..RunConfig::default() };
    let mut cmd = guest_command(p, env_id, "wine", &c, DirectX::Gdi, Graphics::Software, false, 0);
    let out = p.logs().join("tool.log");
    std::fs::create_dir_all(p.logs()).ctx("Could not create the log folder")?;
    let f = std::fs::File::create(&out).ctx("Could not create the log")?;
    cmd.args(argv).stdin(Stdio::null()).stdout(f.try_clone().ctx("Could not create the log")?).stderr(f);
    let mut child = cmd.spawn().ctx("Could not start Box64")?;
    let end = Instant::now() + timeout;
    let ok = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s.success(),
            _ if Instant::now() > end => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
            _ => std::thread::sleep(Duration::from_millis(50)),
        }
    };
    process::finish(&p.rootfs(), Duration::from_secs(6));
    drop(x);
    let text = std::fs::read_to_string(out).unwrap_or_default();
    if ok {
        Ok(text)
    } else {
        winos_core::invalid(format!("The Windows tool failed. {}", text.lines().last().unwrap_or("")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arguments_split_like_a_shell() {
        assert_eq!(split_args(r#"-w  "C:\My Games\x.sav" --a="b c" """#), ["-w", r"C:\My Games\x.sav", "--a=b c", ""]);
        assert!(split_args("   ").is_empty());
    }
    #[test]
    fn guest_environment_is_complete_and_clean() {
        let p = Paths::new("/data/data/com.winosapp/files");
        let mut c = RunConfig::default();
        c.env.insert("LD_PRELOAD".into(), "bad".into());
        c.env.insert("FOO".into(), "1".into());
        let cmd = guest_command(&p, "main", "wine", &c, DirectX::Gdi, Graphics::Software, false, 20700);
        let get = |k: &str| cmd.get_envs().find(|e| e.0 == k).and_then(|e| e.1).map(|v| v.to_string_lossy().into_owned());
        assert_eq!(get("TZ").unwrap(), "<+0545>-5:45");
        assert_eq!(get("WINEPREFIX").unwrap(), "/data/data/com.winosapp/files/envs/main/prefix");
        assert_eq!(get("WINEDEBUG").unwrap(), "fixme-all", "Wine must report why a program fails");
        assert_eq!((get("LD_PRELOAD"), get("FOO")), (None, Some("1".into())));
    }
}
