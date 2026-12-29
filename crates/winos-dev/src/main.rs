//! `winos-dev setup` installs the runtime, `winos-dev run FILE [steps...]` starts a program and
//! plays input steps: `wait:MS`, `shot:FILE.png`, `click:X,Y`, `dbl:X,Y`, `type:TEXT`, `key:CODE`, `windows`, `audio`.
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use winos_runtime::audio::NullOutput;
use winos_runtime::core::assets::Assets;
use winos_runtime::core::model::OpenGl;
use winos_runtime::probe::Device;
use winos_runtime::service::{Job, Outcome};
use winos_runtime::session::{Phase, Session};
use winos_runtime::xserver::Input;
use winos_runtime::Service;

type Res<T> = Result<T, Box<dyn std::error::Error>>;

pub fn save_png(path: &str, w: u32, h: u32, rgb: &[u8]) -> Res<()> {
    let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path)?), w, h);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.write_header()?.write_image_data(rgb)?;
    Ok(())
}
fn wait_job(s: &Service) -> Res<Job> {
    let mut last = String::new();
    loop {
        if let Some(j) = s.snapshot().job {
            let line = format!("{:>3}% {}", (j.progress * 100.0) as i32 / 10 * 10, j.detail);
            if line != last {
                println!("  {line}");
                last = line;
            }
        }
        if let Some(j) = s.take_job() {
            return match &j.error {
                Some(e) => Err(e.clone().into()),
                None => Ok(j),
            };
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}
fn shot(s: &Session, file: &str) -> Res<()> {
    let r = s.x.with_frame(0, Duration::from_secs(1), |f| {
        let rgb: Vec<u8> = f.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
        (f.w as u32, f.h as u32, rgb)
    });
    let Some((_, (w, h, rgb))) = r else { return Err("no frame".into()) };
    save_png(file, w, h, &rgb)
}
/// `X,Y,RRGGBB` must be on the screen now; `xx` accepts any value of that colour.
fn pixel(s: &Session, v: &str) -> Res<()> {
    let mut parts = v.split(',');
    let (Some(x), Some(y), Some(want)) = (parts.next(), parts.next(), parts.next()) else { return Err("pixel:X,Y,RRGGBB".into()) };
    let (x, y): (usize, usize) = (x.parse()?, y.parse()?);
    let got = s.x.with_frame(0, Duration::from_secs(1), |f| f.px.get(y * f.w as usize + x).copied());
    let Some((_, Some(p))) = got else { return Err("no frame".into()) };
    let got = format!("{:06x}", p & 0xff_ffff);
    let matches = want.len() == 6
        && (0..3).all(|i| {
            let (w, g) = (&want[i * 2..i * 2 + 2], &got[i * 2..i * 2 + 2]);
            w == "xx" || u8::from_str_radix(w, 16).is_ok_and(|w| u8::from_str_radix(g, 16).is_ok_and(|g| w.abs_diff(g) <= 3))
        });
    if !matches {
        return Err(format!("pixel {x},{y} is {got}, not {want}").into());
    }
    println!("pixel {x},{y} {got}");
    Ok(())
}
fn focused(s: &Session) -> Res<winos_runtime::xserver::Rect> {
    let l = s.x.windows();
    Ok(l.iter().find(|w| w.focused).or(l.first()).ok_or("no window")?.rect)
}
fn steps(s: &Session, list: &[String]) -> Res<()> {
    let click = |v: &str, n: u8| -> Res<()> {
        let (x, y) = v.split_once(',').ok_or("click:X,Y")?;
        s.x.input(Input::Move(x.parse()?, y.parse()?));
        for _ in 0..n {
            std::thread::sleep(Duration::from_millis(80));
            s.x.input(Input::Button(1, true));
            std::thread::sleep(Duration::from_millis(80));
            s.x.input(Input::Button(1, false));
        }
        Ok(())
    };
    for st in list {
        let (k, v) = st.split_once(':').unwrap_or((st, ""));
        match k {
            "wait" => std::thread::sleep(Duration::from_millis(v.parse()?)),
            "shot" => shot(s, v)?,
            "pixel" => pixel(s, v)?,
            // The session log says which renderer this program was really given.
            "log" => {
                let log = std::fs::read_to_string("/data/data/com.winosapp/files/logs/last-run.log")?;
                if !log.contains(v) {
                    return Err(format!("the session log does not say {v}").into());
                }
                println!("log says {v}");
            }
            "click" => click(v, 1)?,
            "dbl" => click(v, 2)?,
            "type" => v.chars().for_each(|c| s.x.input(Input::Char(c))),
            "key" => {
                let c = v.parse()?;
                s.x.input(Input::Key(c, true));
                s.x.input(Input::Key(c, false));
            }
            "combo" => {
                let k = v.split(',').map(str::parse).collect::<Result<Vec<u8>, _>>()?;
                k.iter().for_each(|k| s.x.input(Input::Key(*k, true)));
                k.iter().rev().for_each(|k| s.x.input(Input::Key(*k, false)));
            }
            // `button:close|max|min` clicks the middle of a title button of the focused window.
            "button" => {
                let r = focused(s)?;
                let w = if std::env::var("WINOS_MODERN").as_deref() == Ok("1") { 25 } else { 18 };
                let n = ["close", "max", "min"].iter().position(|b| *b == v).ok_or("close, max or min")? as i32;
                click(&format!("{},{}", r.x + r.w - 5 - w / 2 - n * w, r.y + 4 + 12), 1)?;
            }
            // `corner:DX,DY` drags the lower right corner of the focused window.
            "corner" => {
                let (dx, dy) = v.split_once(',').ok_or("corner:DX,DY")?;
                let (dx, dy, r) = (dx.parse::<i32>()?, dy.parse::<i32>()?, focused(s)?);
                let (x, y) = (r.x + r.w - 2, r.y + r.h - 2);
                s.x.input(Input::Move(x, y));
                std::thread::sleep(Duration::from_millis(300));
                s.x.input(Input::Button(1, true));
                for i in 1..=10 {
                    std::thread::sleep(Duration::from_millis(60));
                    s.x.input(Input::Move(x + dx * i / 10, y + dy * i / 10));
                }
                // Slow computers handle the last movement late; it must come before the release.
                std::thread::sleep(Duration::from_millis(700));
                s.x.input(Input::Move(x + dx, y + dy));
                std::thread::sleep(Duration::from_millis(500));
                s.x.input(Input::Button(1, false));
            }
            "windows" => s.x.windows().iter().for_each(|w| println!("  window {:?} class={} {:?} focused={}", w.title, w.class, w.rect, w.focused)),
            "clip" => s.x.input(Input::Clipboard(v.into())),
            "clipget" => println!("  clipboard from guest: {:?}", s.x.take_clipboard()),
            // `pad:BUTTONS,LX,LY` moves a virtual controller.
            "pad" => {
                let v: Vec<f32> = v.split(',').map(str::parse).collect::<Result<_, _>>()?;
                let p = s.pads.as_ref().ok_or("no controller service")?;
                p.connect(0, Some("Test pad".into()));
                p.update(0, winos_runtime::gamepad::Pad { buttons: v[0] as u16, axes: [v[1], v[2], 0.0, 0.0], ..Default::default() });
            }
            "procs" => s.processes().iter().for_each(|p| println!("  process {} {} {} KB", p.pid, p.name, p.memory_kb)),
            "audio" => {
                println!("  audio streams={} bytes={}", s.audio.streams.load(std::sync::atomic::Ordering::Relaxed), s.audio.bytes.load(std::sync::atomic::Ordering::Relaxed))
            }
            _ => return Err(format!("unknown step {st}").into()),
        }
    }
    Ok(())
}
/// `winos-dev ui WIDTHxHEIGHT@SCALE [steps]`: drives the real interface without a phone.
/// Steps: `page:NAME`, `tap:X,Y`, `swipe:X,Y,DY`, `text:T`, `hold:X,Y`, `drag:X,Y,X,Y`, `resize:WxH@S`, `insets:T,R,B,L`, `kb:DP`, `settle` (animations end), `back`, `launch:ID`, `dark:0|1`, `wait:MS`, `phase` (until a session runs), `shot:FILE`.
fn ui_run(svc: Arc<Service>, size: &str, list: &[String]) -> Res<()> {
    use winos_ui::play::{Phase as P, Touch};
    use winos_ui::{App, HostEvent, Page};
    let parse = |size: &str| -> Res<(i32, i32, f32)> {
        let (wh, k) = size.split_once('@').ok_or("WxH@S")?;
        let (w, h) = wh.split_once('x').ok_or("WxH@S")?;
        Ok((w.parse()?, h.parse()?, k.parse()?))
    };
    let (mut w, mut h, mut k) = parse(size)?;
    let mut app = App::new(svc.clone(), w, h, k, None);
    let mut t = 0.0;
    let mut frames = |app: &mut App, first: Vec<HostEvent>, n: usize| {
        let mut e = first;
        for _ in 0..n {
            t += 0.016;
            app.frame(std::mem::take(&mut e), 0.016);
        }
    };
    let touch = |phase, x, y, t| HostEvent::Touch(Touch { finger: 0, phase, x, y, t });
    frames(&mut app, vec![], 3);
    for st in list {
        let (c, v) = st.split_once(':').unwrap_or((st, ""));
        let nums: Vec<f32> = v.split(',').filter_map(|n| n.parse().ok()).collect();
        match c {
            "page" => app.go(Page::from_name(v)),
            "tap" => frames(&mut app, vec![touch(P::Down, nums[0], nums[1], 0.0), touch(P::Up, nums[0], nums[1], 0.05)], 3),
            "swipe" => {
                frames(&mut app, vec![touch(P::Down, nums[0], nums[1], 0.0)], 1);
                for i in 1..=10 {
                    frames(&mut app, vec![touch(P::Move, nums[0], nums[1] + nums[2] * i as f32 / 10.0, 0.0)], 1);
                }
                frames(&mut app, vec![touch(P::Move, nums[0], nums[1] + nums[2], 0.0)], 8);
                frames(&mut app, vec![touch(P::Up, nums[0], nums[1] + nums[2], 0.0)], 40);
            }
            // Rests a finger for long enough to open a menu; `drag:X,Y,TOX,TOY` then moves it.
            "hold" | "drag" => {
                frames(&mut app, vec![touch(P::Down, nums[0], nums[1], 0.0)], 40);
                let to = if c == "drag" { (nums[2], nums[3]) } else { (nums[0], nums[1]) };
                for i in 1..=10 {
                    let f = i as f32 / 10.0;
                    frames(&mut app, vec![touch(P::Move, nums[0] + (to.0 - nums[0]) * f, nums[1] + (to.1 - nums[1]) * f, 0.0)], 1);
                }
                frames(&mut app, vec![touch(P::Up, to.0, to.1, 0.0)], 3);
            }
            // The display turns, as in `resize:2340x1080@2.75`. `insets` follows on its own.
            "resize" => {
                (w, h, k) = parse(v)?;
                app.resize(w, h, k);
                frames(&mut app, vec![], 3);
            }
            "settle" => frames(&mut app, vec![], 45),
            "kb" => frames(&mut app, vec![HostEvent::KeyboardHeight(nums[0])], 8),
            "text" => frames(&mut app, vec![HostEvent::Text(v.into())], 2),
            "enter" => frames(&mut app, vec![HostEvent::Enter], 2),
            "ended" => {
                while svc.session().is_some_and(|s| s.phase() != Phase::Ended) {
                    std::thread::sleep(Duration::from_millis(20));
                    frames(&mut app, vec![], 1);
                }
                frames(&mut app, vec![], 3);
            }
            "back" => frames(&mut app, vec![HostEvent::Back], 2),
            // As from a shortcut on the home screen.
            "launch" => frames(&mut app, vec![HostEvent::Launch(v.into())], 2),
            "dark" => frames(&mut app, vec![HostEvent::Dark(v == "1")], 2),
            "insets" => frames(&mut app, vec![HostEvent::Insets([nums[0], nums[1], nums[2], nums[3]])], 2),
            "wait" => {
                std::thread::sleep(Duration::from_millis(v.parse()?));
                frames(&mut app, vec![], 3);
            }
            "job" => {
                while svc.snapshot().job.is_some_and(|j| !j.done) {
                    std::thread::sleep(Duration::from_millis(20));
                    frames(&mut app, vec![], 1);
                }
                frames(&mut app, vec![], 3);
            }
            "phase" => {
                while svc.session().is_some_and(|s| s.phase() == Phase::Starting) {
                    std::thread::sleep(Duration::from_millis(20));
                    frames(&mut app, vec![], 1);
                }
                frames(&mut app, vec![], 2);
            }
            "pick" => {
                let f = Path::new(v);
                let e = HostEvent::Picked { pick: winos_ui::Pick::Program, name: f.file_name().unwrap().to_string_lossy().into(), file: std::fs::File::open(f)? };
                frames(&mut app, vec![e], 1);
            }
            "cmds" => println!("  host commands: {:?}", app.take_cmds()),
            "shot" => {
                // Long enough for animations to finish.
                frames(&mut app, vec![], 45);
                let start = Instant::now();
                app.frame(vec![], 0.016);
                println!("  {v}: frame {:?}", start.elapsed());
                let cv = app.canvas();
                // Compose over the guest picture the way SurfaceFlinger does.
                let guest = app.guest_view().zip(svc.session());
                let pic = guest.and_then(|(r, s)| s.x.with_frame(0, Duration::ZERO, |f| (r, f.w, f.h, f.px.clone())).map(|x| x.1));
                let mut rgb = Vec::with_capacity((w * h * 3) as usize);
                for (i, p) in cv.px.iter().enumerate() {
                    let (x, y) = ((i as i32 % w) as f32 / k, (i as i32 / w) as f32 / k);
                    let below = pic
                        .as_ref()
                        .and_then(|(r, gw, gh, px)| r.contains(x, y).then(|| px[(((y - r.y) / r.h * *gh as f32) as i32 * gw + ((x - r.x) / r.w * *gw as f32) as i32) as usize]));
                    let b = below.unwrap_or(0);
                    let inv = 255 - p[3] as u32;
                    for (c, s) in [(p[0], 16), (p[1], 8), (p[2], 0)] {
                        rgb.push((c as u32 + (b >> s & 255) * inv / 255).min(255) as u8);
                    }
                }
                save_png(v, w as u32, h as u32, &rgb)?;
            }
            _ => return Err(format!("unknown step {st}").into()),
        }
    }
    if let Some(s) = svc.session() {
        s.close();
        while s.phase() != Phase::Ended {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    Ok(())
}
fn main() -> Res<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let files = std::env::var("WINOS_FILES").unwrap_or("/data/data/com.winosapp/files".into());
    let assets = std::env::var("WINOS_ASSETS").unwrap_or("resources".into());
    // An APK works as an asset source too, which tests the exact file a phone installs.
    let assets = if assets.ends_with(".apk") { Assets::apk(Path::new(&assets))? } else { Assets::dir(assets) };
    let mut device = Device::detect();
    if let Ok(g) = std::env::var("WINOS_GPU") {
        device.kgsl = true;
        device.set_gpu(&g);
    }
    // Tests on a computer without a graphics chip run the bridge on its software Vulkan driver.
    device.allow_software_vulkan = std::env::var("WINOS_VK_SOFTWARE").as_deref() == Ok("1");
    let svc = Service::new(PathBuf::from(files), assets, Arc::new(NullOutput), device);
    svc.set_host(None, 9 * 3600);
    if let Ok(v) = std::env::var("WINOS_BOX64") {
        svc.update(|s| s.settings.box64 = v);
    }
    if let Ok(v) = std::env::var("WINOS_OPENGL") {
        svc.update(|s| s.settings.run.opengl = if v == "zink" { OpenGl::Zink } else { OpenGl::Software });
    }
    if let Ok(v) = std::env::var("WINOS_MODERN") {
        println!("modern: {:?}", svc.set_modern_windows(v == "1"));
    }
    match args.first().map(String::as_str) {
        // Exercises environments, backups and components on real files: `selftest COMPONENT.tzst`.
        Some("selftest") => {
            let count = || svc.snapshot().state.envs.len();
            let expect = |ok: bool, what: &str| if ok { println!("ok   {what}") } else { panic!("FAILED {what}") };
            let marker = |id: &str| svc.paths.prefix(id).join("drive_c/users/xuser/Documents/note.txt");
            svc.create_env("Test")?;
            wait_job(&svc)?;
            expect(svc.paths.prefix("test").join("drive_c/windows/system32/kernel32.dll").is_file(), "new environment has its Windows files");
            std::fs::write(marker("test"), "keep me")?;
            svc.backup_env("test")?;
            let Outcome::Backup(f, None) = wait_job(&svc)?.outcome else { return Err("no complete backup".into()) };
            println!("     backup size {} MB", std::fs::metadata(&f)?.len() >> 20);
            svc.reset_env("test", false)?;
            wait_job(&svc)?;
            expect(!marker("test").exists() && svc.paths.prefix("test").join("system.reg").is_file(), "reset removes documents and keeps a working prefix");
            let before = count();
            svc.restore_env(std::fs::File::open(&f)?)?;
            wait_job(&svc)?;
            expect(count() == before + 1 && std::fs::read_to_string(marker("restored"))? == "keep me", "backup restores as a new environment");
            for id in ["test", "restored"] {
                svc.delete_env(id)?;
                wait_job(&svc)?;
                expect(!svc.paths.env(id).exists(), "environment deleted");
            }
            expect(svc.delete_env("main").is_err(), "the main environment cannot be deleted");
            svc.delete_file(&f)?;
            let c = Path::new(&args[1]);
            svc.import_component(std::fs::File::open(c)?, &c.file_name().unwrap().to_string_lossy())?;
            wait_job(&svc)?;
            expect(svc.snapshot().components.iter().any(|c| !c.bundled), "component imported");
            svc.import_component(std::fs::File::open("Cargo.toml")?, "box64-9.9.tzst")?;
            expect(wait_job(&svc).is_err(), "a fake component is refused");
        }
        // One task on an environment: `task backup ID`, `task restore FILE`, `task keep ID`, `task erase ID`. `cancel:MS` stops it.
        Some("task") => {
            match args[1].as_str() {
                "backup" => svc.backup_env(&args[2])?,
                "restore" => svc.restore_env(std::fs::File::open(&args[2])?)?,
                how => svc.reset_env(&args[2], how == "keep")?,
            }
            if let Some(ms) = args.get(3).and_then(|a| a.strip_prefix("cancel:")) {
                std::thread::sleep(Duration::from_millis(ms.parse()?));
                svc.cancel_job();
            }
            let t = Instant::now();
            let j = wait_job(&svc);
            println!("{:.1} s, {:?}", t.elapsed().as_secs_f32(), j.map(|j| j.outcome));
        }
        // Only the display server, for programs that run on this computer: `x WIDTHxHEIGHT SECONDS FILE`.
        Some("x") => {
            let (w, h) = args[1].split_once('x').ok_or("WxH")?;
            let x = winos_runtime::xserver::XServer::start(Path::new("/tmp/.X11-unix/X0"), Path::new("/tmp/winos-shm/SM0"), w.parse()?, h.parse()?)?;
            let end = Instant::now() + Duration::from_secs(args[2].parse()?);
            let (mut seen, mut frames) = (0, 0);
            while Instant::now() < end {
                if let Some((n, _)) = x.with_frame(seen, Duration::from_millis(200), |_| ()) {
                    (seen, frames) = (n, frames + 1);
                }
            }
            println!("windows {:?}\nframes {frames}", x.windows());
            let (_, (w, h, rgb)) = x
                .with_frame(0, Duration::from_secs(1), |f| (f.w as u32, f.h as u32, f.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect::<Vec<u8>>()))
                .ok_or("no frame")?;
            save_png(&args[3], w, h, &rgb)?;
        }
        Some("icon") => {
            let n: i32 = args[2].parse()?;
            let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(&args[3])?), n as u32, n as u32);
            e.set_color(png::ColorType::Rgba);
            e.set_depth(png::BitDepth::Eight);
            e.write_header()?.write_image_data(&winos_ui::brand_image(&args[1], n))?;
        }
        Some("ui") => return ui_run(svc, &args[1], &args[2..]),
        Some("setup") => {
            let t = Instant::now();
            svc.install_runtime()?;
            wait_job(&svc)?;
            println!("runtime ready after {:?}, missing: {:?}", t.elapsed(), svc.verify_runtime());
            println!("start test: {:?}", svc.snapshot().state.start_check.map(|c| (c.ok, c.text)));
        }
        Some("run" | "tool") => {
            let logging = std::env::var_os("WINOS_LOG").is_some();
            svc.update(|s| s.settings.logging = logging);
            let t = Instant::now();
            if args[0] == "run" {
                let f = Path::new(&args[1]);
                svc.import_file(std::fs::File::open(f)?, &f.file_name().unwrap().to_string_lossy(), "main")?;
                let Outcome::Draft(d) = wait_job(&svc)?.outcome else { return Err("no draft".into()) };
                println!("draft: {} | {:?} | {} | {} | icon {:?}", d.name, d.kind, d.arch, d.path, d.icon.as_ref().map(|i| (i.w, i.h)));
                let id = svc.add_app(&d)?;
                svc.launch(&id)?;
                // The heavy part of starting now runs in the background: wait for the session
                // to appear, or for the background attempt to fail, instead of assuming either
                // one has already happened by the time `launch` returns.
                while svc.session().is_none() && svc.starting() && t.elapsed() < Duration::from_secs(20) {
                    std::thread::sleep(Duration::from_millis(20));
                }
                if svc.session().is_none() {
                    if let Some(e) = svc.snapshot().state.app(&id).and_then(|a| a.last_error.clone()) {
                        return Err(e.into());
                    }
                }
            } else {
                svc.launch_tool(&args[1], &std::env::var("WINOS_ENV").unwrap_or("main".into()), &args[1].split(' ').collect::<Vec<_>>())?;
                while svc.session().is_none() && svc.starting() && t.elapsed() < Duration::from_secs(20) {
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
            let s = svc.session().ok_or("no session (preparing the environment failed; pass WINOS_LOG=1 and check the log above)")?;
            while s.phase() == Phase::Starting && t.elapsed() < Duration::from_secs(180) {
                std::thread::sleep(Duration::from_millis(50));
            }
            println!("phase {:?} after {:?}", s.phase(), t.elapsed());
            steps(&s, &args[2..])?;
            if s.phase() != Phase::Ended {
                s.close();
            }
            while s.phase() != Phase::Ended && t.elapsed() < Duration::from_secs(600) {
                std::thread::sleep(Duration::from_millis(50));
            }
            println!("ended, exit {:?}, left over: {:?}", s.exit_code(), s.processes());
            if let Some(r) = s.failure.lock().unwrap().as_ref() {
                println!("reason: {r}");
            }
            if logging || !s.had_window.load(std::sync::atomic::Ordering::Relaxed) {
                println!("--- log\n{}", s.log_tail());
            }
            if let Some(Outcome::Installed(l, _)) = svc.take_job().map(|j| j.outcome) {
                println!("installed programs: {l:?}");
            }
        }
        _ => println!("usage: winos-dev setup | ui SIZE [steps] | icon KIND SIZE FILE | run FILE [steps] | tool 'notepad' [steps]"),
    }
    Ok(())
}
