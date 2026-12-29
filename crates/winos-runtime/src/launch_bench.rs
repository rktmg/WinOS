//! Times the WinOS side of starting a Windows program, on a copy of a real runtime.
//! Run with `WINOS_BENCH_DIR=<copy of the app's files folder>` and
//! `cargo test --release -p winos-runtime launch_prep -- --ignored --nocapture`.
use crate::{environment, patches, window_look};
use std::time::Instant;
use winos_core::paths::Paths;
use winos_core::store::Store;

fn time<T>(name: &str, n: u32, mut f: impl FnMut() -> T) {
    let mut worst = 0.0f64;
    let mut total = 0.0f64;
    for _ in 0..n {
        let t = Instant::now();
        let _ = f();
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        total += ms;
        worst = worst.max(ms);
    }
    println!("BENCH {name:<28} avg {:>8.2} ms  worst {:>8.2} ms  ({n} runs)", total / n as f64, worst);
}

#[test]
#[ignore]
fn launch_prep() {
    let Some(dir) = std::env::var_os("WINOS_BENCH_DIR") else { return };
    let p = Paths::new(&dir);
    let (state, _) = Store::new(std::path::Path::new(&dir).join("winos.json")).load();
    let c = state.settings.run.clone();
    let modern = state.settings.modern_windows;
    let d = c.directx;
    time("patches::apply", 5, || patches::apply(&p).unwrap());
    time("link_drives", 5, || environment::link_drives(&p, "main", None).unwrap());
    time("apply_registry", 5, || environment::apply_registry(&p, "main", &c, d).unwrap());
    time("window_look::apply", 5, || window_look::apply(&p, "main", modern).unwrap());
    time("programs (scan)", 5, || environment::programs(&p, "main"));
    println!("BENCH user.reg bytes {}", std::fs::metadata(p.prefix("main").join("user.reg")).map(|m| m.len()).unwrap_or(0));
}
