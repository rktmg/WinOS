//! `winos-dev setup` installs the runtime, `winos-dev run FILE [steps...]` starts a program and
//! plays input steps: `wait:MS`, `shot:FILE.png`, `click:X,Y`, `dbl:X,Y`, `type:TEXT`, `key:CODE`, `windows`, `audio`.
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use winos_runtime::audio::NullOutput;
use winos_runtime::core::assets::Assets;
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
            "windows" => s.x.windows().iter().for_each(|w| println!("  window {:?} class={} {:?} focused={}", w.title, w.class, w.rect, w.focused)),
            "clip" => s.x.input(Input::Clipboard(v.into())),
            "clipget" => println!("  clipboard from guest: {:?}", s.x.take_clipboard()),
            "procs" => s.processes().iter().for_each(|p| println!("  process {} {} {} KB", p.pid, p.name, p.memory_kb)),
            "audio" => println!("  audio streams={} bytes={}", s.audio.streams.load(std::sync::atomic::Ordering::Relaxed), s.audio.bytes.load(std::sync::atomic::Ordering::Relaxed)),
            _ => return Err(format!("unknown step {st}").into()),
        }
    }
    Ok(())
}
fn main() -> Res<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let files = std::env::var("WINOS_FILES").unwrap_or("/data/data/com.winosapp/files".into());
    let assets = std::env::var("WINOS_ASSETS").unwrap_or("resources".into());
    let svc = Service::new(PathBuf::from(files), Assets::dir(assets), Arc::new(NullOutput), Device::detect());
    svc.set_host(None, 9 * 3600);
    match args.first().map(String::as_str) {
        Some("setup") => {
            let t = Instant::now();
            svc.install_runtime()?;
            wait_job(&svc)?;
            println!("runtime ready after {:?}, missing: {:?}", t.elapsed(), svc.verify_runtime());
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
            } else {
                svc.launch_tool(&args[1], "main", &args[1].split(' ').collect::<Vec<_>>())?;
            }
            let s = svc.session().ok_or("no session")?;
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
            if logging || !s.had_window.load(std::sync::atomic::Ordering::Relaxed) {
                println!("--- log\n{}", s.log_tail());
            }
            if let Some(Outcome::Installed(l, _)) = svc.take_job().map(|j| j.outcome) {
                println!("installed programs: {l:?}");
            }
        }
        _ => println!("usage: winos-dev setup | run FILE [steps] | tool 'notepad' [steps]"),
    }
    Ok(())
}
