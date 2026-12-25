//! Feature inventory. Taps everything on every screen and records what happens, so a change of
//! appearance cannot remove an action unnoticed. `docs/ui-inventory.txt` holds the actions of 0.1.2,
//! recorded with this file before the redesign. `WINOS_INVENTORY=/tmp/list.txt` also saves the new list.
use crate::app::{App, *};
use crate::canvas::R;
use crate::play::{Phase as P, Touch};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use winos_runtime::audio::NullOutput;
use winos_runtime::core::model::{Activity, AppKind, Environment, RunConfig};
use winos_runtime::install;
use winos_runtime::probe::Device;
use winos_runtime::service::{Draft, Service};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fixture {
    /// Nothing installed.
    Fresh,
    /// Windows support installed, no programs.
    Empty,
    Full,
}
pub fn service(f: Fixture) -> Arc<Service> {
    static N: AtomicUsize = AtomicUsize::new(0);
    let d = std::env::temp_dir().join(format!("winos-ui-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&d);
    let mut dev = Device::default();
    (dev.arch, dev.cores, dev.memory_mb, dev.page_size, dev.model, dev.android) = ("aarch64", 8, 7600, 4096, "Test phone".into(), "16".into());
    dev.set_gpu("Mali-G52 MC2");
    let put = |p: PathBuf, t: &str| {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, t).unwrap();
    };
    let paths = winos_runtime::core::paths::Paths::new(&d);
    if f != Fixture::Fresh {
        install::verify(&paths).iter().for_each(|m| put(paths.rootfs().join(m), ""));
        put(paths.rootfs().join(".winos-version"), install::RUNTIME_VERSION);
        put(paths.prefix("main").join("drive_c/app/Alpha.exe"), "x");
        put(paths.prefix("main").join("drive_c/app/Setup.exe"), "x");
        put(paths.logs().join("last-run.log"), "a log line\n");
    }
    if f == Fixture::Full {
        put(paths.shared().join("Beta.exe"), "x");
        put(paths.shared().join("notes.txt"), "x");
        put(paths.shared().join("folder/inner.exe"), "x");
        put(paths.backups().join("Main.zip"), "x");
    }
    let s = Service::new(d.clone(), winos_runtime::core::assets::Assets::dir(d.join("none")), Arc::new(NullOutput), dev);
    if f == Fixture::Full {
        s.update(|s| {
            let app = |id: &str, name: &str, path: &str, kind, last_run| App_ {
                id: id.into(),
                name: name.into(),
                path: path.into(),
                kind,
                env_id: "main".into(),
                arch: "x64".into(),
                publisher: "Test".into(),
                added: 5,
                last_run,
                ..App_::default()
            };
            let cfg = RunConfig { env: [("NAME".into(), "1".into())].into(), dll_overrides: [("d3d9".into(), "native".into())].into(), ..RunConfig::default() };
            s.apps = vec![
                app("alpha", "Alpha", "C:\\app\\Alpha.exe", AppKind::Program, 900),
                app("setup", "Setup", "C:\\app\\Setup.exe", AppKind::Installer, 800),
                App_ { config: Some(cfg), last_error: Some("It failed".into()), ..app("gone", "Gone", "C:\\app\\Gone.exe", AppKind::Program, 700) },
                App_ { favorite: true, ..app("fav", "Faved", "C:\\app\\Alpha.exe", AppKind::Program, 600) },
            ];
            s.envs.push(Environment { id: "second".into(), name: "Second".into(), ..Environment::default() });
            s.settings.run.env.insert("GLOBAL".into(), "1".into());
            s.start_check = Some(Activity { time: 1, text: "A Windows program started in 2 s".into(), ok: true });
            s.activity = vec![Activity { time: 1, text: "Closed Alpha".into(), ok: true }, Activity { time: 1, text: "Gone did not start".into(), ok: false }];
        });
    }
    s
}
type App_ = winos_runtime::core::model::App;

pub struct Rig {
    pub app: App,
    svc: Arc<Service>,
    t: f32,
}
impl Drop for Rig {
    fn drop(&mut self) {
        for _ in 0..400 {
            if self.svc.snapshot().job.is_none_or(|j| j.done) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let _ = std::fs::remove_dir_all(&self.svc.paths.files);
    }
}
impl Rig {
    pub fn new(f: Fixture, w: i32, h: i32, scale: f32) -> Self {
        let svc = service(f);
        Self { app: App::new(svc.clone(), w, h, scale, None), svc, t: 0.0 }
    }
    pub fn frames(&mut self, mut e: Vec<HostEvent>, n: usize) {
        for _ in 0..n {
            self.t += 0.03;
            self.app.frame(std::mem::take(&mut e), 0.03);
        }
    }
    /// Long enough for every animation to finish.
    pub fn settle(&mut self) {
        for _ in 0..5 {
            self.t += 0.1;
            self.app.frame(vec![], 0.1);
        }
    }
    pub fn tap(&mut self, x: f32, y: f32) {
        let t = |phase| HostEvent::Touch(Touch { finger: 0, phase, x, y, t: 0.0 });
        self.frames(vec![t(P::Down)], 1);
        self.frames(vec![t(P::Up)], 1);
    }
}

type Start = (String, Fixture, i32, Box<dyn Fn(&mut App)>);
fn starts() -> Vec<Start> {
    use Fixture::*;
    let mut v: Vec<Start> = vec![];
    let pages = [Page::Home, Page::Apps, Page::Add, Page::Runtime, Page::Files, Page::Settings, Page::Diagnostics];
    for (f, w) in [(Fresh, 400), (Empty, 400), (Full, 400), (Full, 1000)] {
        for p in pages.clone() {
            if p != Page::Settings {
                v.push((format!("{f:?} {w} {p:?}"), f, w, Box::new(move |a| a.go(p.clone()))));
            }
        }
        v.push((format!("{f:?} {w} Settings list"), f, w, Box::new(|a| a.go(Page::Settings))));
        for i in 0..10 {
            v.push((format!("{f:?} {w} Settings {i}"), f, w, Box::new(move |a| a.open_section(i))));
        }
    }
    for id in ["alpha", "setup", "gone"] {
        v.push((format!("Full 400 App {id}"), Full, 400, Box::new(move |a| a.go(Page::App(id.into())))));
    }
    for tab in 1..4 {
        v.push((
            format!("Full 400 Files {tab}"),
            Full,
            400,
            Box::new(move |a| {
                a.go(Page::Files);
                a.file_tab = tab;
            }),
        ));
    }
    v.push((
        "Full 400 Files phone".into(),
        Full,
        400,
        Box::new(|a| {
            a.set_phone(Some(a.svc.paths.shared()));
            a.go(Page::Files);
            a.file_tab = 2;
        }),
    ));
    v.push((
        "Full 400 Apps list".into(),
        Full,
        400,
        Box::new(|a| {
            a.svc.update(|s| s.settings.list_view = true);
            a.go(Page::Apps);
        }),
    ));
    v.push((
        "Full 400 Draft".into(),
        Full,
        400,
        Box::new(|a| {
            a.go(Page::Add);
            a.draft = Some(Draft {
                name: "New".into(),
                path: "D:\\a\\one.exe".into(),
                others: vec!["D:\\a\\two.exe".into()],
                env_id: "main".into(),
                warning: Some("Careful".into()),
                ..Draft::default()
            });
        }),
    ));
    v.push((
        "Full 400 Installed".into(),
        Full,
        400,
        Box::new(|a| {
            a.dialog = Some(Dialog::Installed {
                list: vec![("One".into(), "C:\\one.exe".into(), String::new(), true), ("Two".into(), "C:\\two.exe".into(), String::new(), true)],
                env: "main".into(),
            })
        }),
    ));
    v.push(("Full 400 Error".into(), Full, 400, Box::new(|a| a.dialog = Some(Dialog::Message { title: "Alpha did not start".into(), body: "A reason".into() }))));
    v
}
fn dialog_name(d: &Option<Dialog>) -> String {
    match d {
        None => String::new(),
        Some(Dialog::Confirm { title, act, .. }) => format!("dialog Confirm {title} {act:?}"),
        Some(Dialog::Message { title, .. }) => format!("dialog Message {title}"),
        Some(Dialog::NewEnv(_)) => "dialog NewEnv".into(),
        Some(Dialog::Pair { dll, app, name, .. }) => format!("dialog Pair {dll} {app:?} {name}"),
        Some(Dialog::Installed { list, .. }) => format!("dialog Installed {:?}", list.iter().map(|l| l.3).collect::<Vec<_>>()),
        // The Start menu took the place of the "More" panel.
        Some(Dialog::Start) => "dialog More".into(),
        Some(Dialog::Activity) => "dialog Activity".into(),
        Some(Dialog::Rename { id, .. }) => format!("dialog Rename {id}"),
    }
}
/// The task that runs or has just finished. It stays visible until the next frame.
fn job(r: &Rig) -> String {
    r.svc.snapshot().job.map(|j| format!("job {}", j.title)).unwrap_or_default()
}
struct Seen {
    view: Vec<String>,
    state: Vec<String>,
    toasts: usize,
}
fn look(r: &Rig) -> Seen {
    let a = &r.app;
    let (focus, menu, toasts) = a.ui_state();
    let base = r.svc.paths.files.to_string_lossy().into_owned();
    let st = r.svc.snapshot().state;
    let draft = a.draft.as_ref().map(|d| format!("draft {} {} {:?} {} {}", d.path, d.name, d.kind, d.env_id, d.args)).unwrap_or_default();
    let view = vec![
        format!("page {:?}", a.page),
        dialog_name(&a.dialog),
        menu.map(|m| format!("menu {m:?}")).unwrap_or_default(),
        focus.map(|f| format!("field {f:x}")).unwrap_or_default(),
        draft,
        format!("filter {}", a.filter),
        format!("tab {}", a.file_tab),
        format!("dir {}", a.dir.to_string_lossy().replace(&base, "")),
        format!("env {}", a.add_env),
        format!("section {}", a.section),
        if a.settings_open { format!("category {}", a.section) } else { String::new() },
        job(r),
    ];
    // One line per value, with the name of the list entry it belongs to.
    let mut state = vec![format!("settings {:?}", st.settings)];
    state.extend(st.apps.iter().map(|x| format!("app {} {:?}", x.id, (&x.name, &x.args, x.favorite, &x.config, x.kind))));
    state.extend(st.envs.iter().map(|x| format!("env {} {:?}", if ["main", "second"].contains(&x.id.as_str()) { &x.id } else { "new" }, (&x.name, x.windows))));
    state.push(format!("apps {}", st.apps.len()));
    Seen { view, state, toasts: toasts.len() }
}
/// Words that differ between two debug texts, so a changed setting is reported by its new value.
fn diff(a: &str, b: &str) -> String {
    let split = |s: &str| s.split(", ").map(str::to_string).collect::<Vec<_>>();
    let (x, y) = (split(a), split(b));
    y.iter().enumerate().filter(|(i, v)| x.get(*i) != Some(v)).map(|v| v.1.clone()).take(3).collect::<Vec<_>>().join(", ")
}
fn effects(r: &mut Rig, before: &Seen) -> Vec<String> {
    let base = r.svc.paths.files.to_string_lossy().into_owned();
    let now = look(r);
    let mut e = vec![];
    for (a, b) in before.view.iter().zip(&now.view) {
        if a != b {
            e.push(if b.is_empty() { format!("closes {}", a.split(' ').take(2).collect::<Vec<_>>().join(" ")) } else { b.clone() });
        }
    }
    for b in &now.state {
        let key: Vec<&str> = b.split(' ').take(if b.starts_with("app ") || b.starts_with("env ") { 2 } else { 1 }).collect();
        let old = before.state.iter().find(|a| a.starts_with(&(key.join(" ") + " ")));
        match old {
            Some(a) if a == b => {}
            Some(a) => e.push(format!("sets {}: {}", key.join(" "), diff(a, b))),
            None => e.push(format!("adds {}", key[0])),
        }
    }
    for c in r.app.take_cmds() {
        match c {
            HostCmd::Bars { .. } | HostCmd::Keyboard(_) => {}
            HostCmd::ShareText(_) => e.push("host ShareText".into()),
            HostCmd::CopyText(_) => e.push("host CopyText".into()),
            c => e.push(format!("host {c:?}").replace(&base, "")),
        }
    }
    let t = r.app.ui_state().2;
    e.extend(t.into_iter().skip(before.toasts).map(|t| format!("toast {}", t.replace(&base, ""))));
    e
}
/// Without folder names and time stamps, which differ in every run.
fn clean(l: &str, base: &str) -> String {
    let l = l.replace(base, "");
    let mut out = String::new();
    for part in l.split_inclusive(|c: char| !c.is_ascii_digit()) {
        let digits = part.trim_end_matches(|c: char| !c.is_ascii_digit());
        out += &if digits.len() >= 10 { part.replace(digits, "N") } else { part.to_string() };
    }
    out
}
fn replay(s: &Start, path: &[(f32, f32)]) -> Rig {
    let mut r = Rig::new(s.1, s.2 / 4, 600, 0.25); // small pixels: only positions matter here
    r.frames(vec![], 2);
    s.3(&mut r.app);
    r.settle();
    for (x, y) in path {
        r.tap(*x, *y);
        r.settle();
    }
    r.app.take_cmds();
    r
}
/// The Start menu and the clock's panel are the same everywhere, so they are explored from Home.
fn shell(name: &str, open: &str) -> bool {
    ["dialog More", "dialog Activity"].contains(&open) && !name.contains(" Home")
}
fn explore(s: &Start, name: &str, path: Vec<(f32, f32)>, out: &mut BTreeSet<String>, done: &mut BTreeSet<String>) {
    let mut r = replay(s, &path);
    r.frames(vec![], 1);
    let mut hits = r.app.hits();
    // The desktop behind a window is the one that the Home page tests.
    if let (Some(w), None) = (r.app.win, &r.app.dialog) {
        hits.retain(|h| h.bottom() > 2400.0 - 56.0 || h.intersect(&w).w > 0.0 && h.intersect(&w).h > 0.0);
    }
    drop(r);
    for h in hits {
        // Inner controls take the tap first; the free corner of a card reaches the card itself.
        for (x, y) in [h.center(), (h.x + 2.0, h.y + 2.0)] {
            let mut r = replay(s, &path);
            let before = look(&r);
            r.tap(x, y);
            let mut jobs = BTreeSet::from([job(&r)]);
            for _ in 0..3 {
                r.frames(vec![], 1); // a menu reports its choice one frame later
                jobs.insert(job(&r));
            }
            jobs.retain(|j| !j.is_empty() && !before.view.contains(j));
            let base = r.svc.paths.files.to_string_lossy().into_owned();
            let mut e = effects(&mut r, &before);
            e.extend(jobs);
            for l in &e {
                out.insert(clean(&format!("{name} | {l}"), &base));
            }
            let (_, menu, _) = r.app.ui_state();
            let open = match menu {
                Some(m) => format!("menu {m:?}"),
                None => clean(&dialog_name(&r.app.dialog), &base),
            };
            if !open.is_empty() && !e.is_empty() && path.len() < 3 && !shell(name, &open) && done.insert(format!("{name} > {open}")) {
                let next = path.iter().copied().chain([(x, y)]).collect();
                explore(s, &format!("{name} > {open}"), next, out, done);
            }
        }
    }
}
fn inventory() -> BTreeSet<String> {
    let next = AtomicUsize::new(0);
    let out = std::sync::Mutex::new(BTreeSet::new());
    std::thread::scope(|sc| {
        for _ in 0..std::thread::available_parallelism().map_or(2, |n| n.get()) {
            sc.spawn(|| {
                let all = starts();
                while let Some(s) = all.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let (mut o, mut d) = Default::default();
                    explore(s, &s.0, vec![], &mut o, &mut d);
                    out.lock().unwrap().extend(o);
                }
            });
        }
    });
    out.into_inner().unwrap()
}

/// A failed task shows a message with its name. How soon depends on the computer, so both mean the task.
fn same(l: &str) -> String {
    let l = l.replace("| dialog Message ", "| job ");
    match l.split_once(" > dialog More") {
        // Fixture and width, then the menu itself.
        Some((page, rest)) => format!("{} Home > dialog More{rest}", page.split(' ').take(2).collect::<Vec<_>>().join(" ")),
        None => l,
    }
}
/// Every action of 0.1.2 still exists. Two differences are known and checked here:
/// - The ten settings categories were a strip on every settings page of a phone. Now they are a list, one step back.
/// - Lines that continue inside the message of a finished task depend on timing and are left out.
#[test]
fn every_action_of_0_1_2_is_still_there() {
    let now = inventory();
    if let Ok(f) = std::env::var("WINOS_INVENTORY") {
        std::fs::write(f, now.iter().cloned().collect::<Vec<_>>().join("\n") + "\n").unwrap();
    }
    let now: BTreeSet<String> = now.iter().map(|l| same(l)).collect();
    let old = include_str!("../../../docs/ui-inventory.txt");
    let mut missing = vec![];
    for l in old.lines().filter(|l| !l.contains("> dialog Message ")) {
        let found = now.contains(&same(l))
            || match l.split_once(" | section ") {
                Some((page, i)) if page.contains(" 400 Settings ") => {
                    let start = page.split(" Settings ").next().unwrap();
                    now.contains(&format!("{start} Settings list | category {i}")) && now.contains(&format!("{page} | closes category {}", page.rsplit(' ').next().unwrap()))
                }
                _ => false,
            };
        if !found {
            missing.push(l);
        }
    }
    assert!(old.lines().count() > 1700, "the list of 0.1.2 is incomplete");
    assert!(missing.is_empty(), "{} actions are gone:\n{}", missing.len(), missing.join("\n"));
}
/// Every screen on small and large displays, in both themes, scrolled to many fractional positions.
#[test]
fn every_screen_fits_and_scrolls_on_every_display() {
    use winos_runtime::core::model::Theme;
    // Width, height and pixels per dp: a small phone, the same on its side, a usual phone, tablets.
    let displays = [(320.0, 480.0, 1.0), (640.0, 300.0, 1.1), (393.0, 780.0, 1.31), (600.0, 900.0, 0.9), (1280.0, 800.0, 0.75)];
    let all = starts();
    let mut seen = BTreeSet::new();
    for s in all.iter().filter(|s| s.2 == 400) {
        for (n, (w, h, k)) in displays.into_iter().enumerate() {
            let mut r = Rig::new(s.1, (w * k) as i32, (h * k) as i32, k);
            let theme = if n % 2 == 0 { Theme::Dark } else { Theme::Light };
            r.app.svc.update(|x| x.settings.theme = theme);
            s.3(&mut r.app);
            r.settle();
            for hit in r.app.hits() {
                if hit.x < -1.0 || hit.right() > w + 1.0 {
                    seen.insert(format!("{} on {w}: {hit:?} leaves the display", s.0));
                }
                // Rows at the end of the visible part are cut off until the page scrolls.
                let desk = h - if h < 480.0 { 46.0 } else { 54.0 };
                let ends = [desk, r.app.win.map_or(desk, |w| w.bottom() - 1.0)];
                let cut = hit.y < 1.0 || ends.iter().any(|e| (hit.bottom() - e).abs() < 1.5) || r.app.dialog.is_some();
                if hit.w < 32.0 || hit.h < 32.0 && !cut {
                    seen.insert(format!("{} on {w}: {hit:?} is too small to tap", s.0));
                }
            }
            let (x, y) = (w * 0.5, h * 0.7);
            let t = |phase, y| HostEvent::Touch(Touch { finger: 0, phase, x, y, t: 0.0 });
            r.frames(vec![t(P::Down, y)], 1);
            for i in 0..60 {
                r.frames(vec![t(P::Move, y - i as f32 * 23.37)], 1);
            }
            r.frames(vec![t(P::Up, y - 1400.0)], 4);
        }
    }
    assert!(seen.is_empty(), "{}", seen.into_iter().collect::<Vec<_>>().join("\n"));
}
#[test]
fn rename_changes_only_the_name() {
    let mut r = Rig::new(Fixture::Full, 400, 800, 1.0);
    let old = r.svc.snapshot().state.app("alpha").unwrap().clone();
    r.app.dialog = Some(Dialog::Rename { id: "alpha".into(), name: old.name.clone() });
    r.settle();
    r.frames(vec![], 1);
    // The field comes first, then the two buttons.
    let h = r.app.hits();
    let field = h.iter().copied().max_by(|a, b| a.w.total_cmp(&b.w)).unwrap();
    let yes = h.iter().copied().filter(|b| b.y > field.y).min_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
    r.tap(field.center().0, field.center().1);
    r.frames(vec![HostEvent::Text(" two".into())], 2);
    r.tap(yes.center().0, yes.center().1);
    r.settle();
    assert!(r.app.dialog.is_none());
    let new = r.svc.snapshot().state.app("alpha").unwrap().clone();
    assert_eq!(new, App_ { name: "Alpha two".into(), ..old });
}
#[test]
fn home_search_finds_programs_settings_and_tools() {
    for (q, n) in [("alp", 1), ("GRAPHICS", 1), ("registry", 1), ("no such thing", 0)] {
        let mut r = Rig::new(Fixture::Full, 400, 800, 1.0);
        r.app.find = q.into();
        r.app.dialog = Some(Dialog::Start);
        r.settle();
        r.frames(vec![], 1);
        let rows: Vec<_> = r.app.hits().into_iter().filter(|h| h.w > 300.0 && h.h == 56.0).collect();
        assert_eq!(rows.len(), n, "{q}");
        if q == "alp" {
            r.tap(rows[0].center().0, rows[0].center().1);
            assert_eq!(r.app.page, Page::App("alpha".into()));
            assert!(r.app.dialog.is_none(), "the menu closes");
            r.frames(vec![HostEvent::Back], 2);
            assert_eq!(r.app.page, Page::Home);
        }
    }
}
#[test]
fn windows_minimize_restore_and_close() {
    let mut r = Rig::new(Fixture::Full, 400, 800, 1.0);
    r.app.open_section(3);
    r.settle();
    let w = r.app.win.unwrap();
    let button = |i: f32| (w.right() - 2.0 - 44.0 * (3.0 - i) + 22.0, w.y + 20.0);
    let (x, y) = button(0.0);
    r.tap(x, y);
    r.settle();
    assert_eq!((r.app.page.clone(), r.app.mini.clone()), (Page::Home, Some(Page::Settings)));
    // The button in the taskbar brings back the category that was open.
    let bar: Vec<R> = r.app.hits().into_iter().filter(|h| h.y > 745.0 && h.h > 50.0).collect();
    let settings = bar.iter().copied().filter(|h| h.right() < 400.0 - 72.0).max_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
    r.tap(settings.center().0, settings.center().1);
    r.settle();
    assert_eq!((r.app.page.clone(), r.app.settings_open, r.app.section), (Page::Settings, true, 3));
    // Maximizing uses the whole desktop.
    let (x, y) = button(1.0);
    r.tap(x, y);
    r.settle();
    let full = r.app.win.unwrap();
    assert!(full.w == 400.0 && full.y == 0.0, "{full:?}");
    r.app.max = false;
    r.settle();
    let (x, y) = button(2.0);
    r.tap(x, y);
    r.settle();
    assert_eq!((r.app.page.clone(), r.app.mini.clone()), (Page::Home, None));
    // Back on the desktop leaves the app and does not open the closed window again.
    r.app.take_cmds();
    r.frames(vec![HostEvent::Back], 1);
    assert!(r.app.take_cmds().contains(&HostCmd::Leave));
}
#[test]
fn a_window_can_be_moved_on_a_wide_display_and_stays_inside() {
    let mut r = Rig::new(Fixture::Full, 1200, 800, 1.0);
    r.app.go(Page::Files);
    r.settle();
    let a = r.app.win.unwrap();
    let t = |phase, x, y| HostEvent::Touch(Touch { finger: 0, phase, x, y, t: 0.0 });
    let (x, y) = (a.x + 200.0, a.y + 18.0);
    r.frames(vec![t(P::Down, x, y)], 1);
    r.frames(vec![t(P::Move, x + 20.0, y)], 1);
    r.frames(vec![t(P::Move, x + 60.0, y + 10.0)], 1);
    r.settle();
    let b = r.app.win.unwrap();
    assert!(b.x > a.x + 30.0 && b.y > a.y, "{a:?} {b:?}");
    r.frames(vec![t(P::Move, x + 5000.0, y - 5000.0)], 1);
    r.frames(vec![t(P::Up, x + 5000.0, y - 5000.0)], 2);
    let c = r.app.win.unwrap();
    assert!(c.right() <= 1200.0 && c.y >= 0.0 && c.w == a.w, "{c:?}");
}
