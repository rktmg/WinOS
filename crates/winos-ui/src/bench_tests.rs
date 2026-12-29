//! Timing of the Home screen buttons on the host. Ignored by default because it prints numbers.
//! Run: cargo test -p winos-ui --release bench_ -- --ignored --nocapture
use crate::app::{HostEvent, Page};
use crate::audit::{Fixture, Rig};
use std::time::{Duration, Instant};

/// Writes a log of about `mb` megabytes, as a long run with the detailed log on leaves behind.
fn big_log(r: &Rig, mb: usize) {
    let p = r.svc.paths.logs().join("last-run.log");
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    let line = "0108:fixme:ntdll:NtQueryInformationProcess class 0x1f addr 0x7fff12345678 len 4\n";
    std::fs::write(&p, line.repeat(mb * 1_000_000 / line.len())).unwrap();
}

fn frame_times(r: &mut Rig, n: usize) -> (Duration, Duration) {
    let (mut sum, mut worst) = (Duration::ZERO, Duration::ZERO);
    for _ in 0..n {
        let t = Instant::now();
        r.frames(vec![], 1);
        let d = t.elapsed();
        sum += d;
        worst = worst.max(d);
    }
    (sum / n as u32, worst)
}

#[test]
#[ignore]
fn bench_home_buttons() {
    let mut r = Rig::new(Fixture::Full, 393, 894, 1.0);
    r.app.resize(393, 894, 1.0);
    r.frames(vec![HostEvent::Insets([44.0, 0.0, 20.0, 0.0])], 3);
    big_log(&r, 5);
    r.frames(vec![], 3);

    // Diagnostics: open it, then the cost of each later frame while it stays open.
    let t = Instant::now();
    r.app.show(&Page::Diagnostics);
    r.frames(vec![], 1);
    println!("bench diagnostics open (first frame): {:?}", t.elapsed());
    let (avg, worst) = frame_times(&mut r, 60);
    println!("bench diagnostics frame with 5 MB log: avg {avg:?}, worst {worst:?}");

    // Apps page for comparison: a page with no log to read.
    let t = Instant::now();
    r.app.show(&Page::Apps);
    r.frames(vec![], 1);
    println!("bench apps open (first frame): {:?}", t.elapsed());
    let (avg, worst) = frame_times(&mut r, 60);
    println!("bench apps frame: avg {avg:?}, worst {worst:?}");

    // Work that a launch does on the UI thread before the program starts, on a library of 800 programs.
    let paths = r.svc.paths.clone();
    for i in 0..800 {
        let dir = paths.prefix("main").join(format!("drive_c/Program Files/Vendor{}/App{}", i % 40, i));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("App{i}.exe")), "x").unwrap();
    }
    let t = Instant::now();
    let before = winos_runtime::environment::programs(&paths, "main");
    println!("bench launch: scan of 800 programs: {:?}", t.elapsed());
    let _ = before;
    let t = Instant::now();
    winos_runtime::environment::link_drives(&paths, "main", None).unwrap();
    println!("bench launch: link drives: {:?}", t.elapsed());
}
