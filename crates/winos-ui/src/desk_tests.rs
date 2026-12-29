//! Desktop, Dashboard, taskbar and windows on phones held upright and on their side, with the bars of a real phone.
use crate::app::{group, page_key, Dialog, HostCmd, HostEvent, Page};
use crate::audit::{Fixture, Rig};
use crate::canvas::R;
use crate::personalize::DESKTOP;
use crate::play::Phase as P;
use winos_runtime::core::model::*;

/// The phone of the user's screenshots, in dp: 1080 x 2460 pixels at 2.75, camera on the short side.
const TALL: (i32, i32) = (393, 894);
const WIDE: (i32, i32) = (894, 393);
fn turn(r: &mut Rig, d: (i32, i32)) {
    r.app.resize(d.0, d.1, 1.0);
    let wide = d.0 > d.1;
    r.frames(vec![HostEvent::Insets([44.0, 0.0, 20.0, if wide { 44.0 } else { 0.0 }])], 1);
    r.settle();
    r.settle();
    r.frames(vec![], 1);
}
fn phone(f: Fixture, d: (i32, i32)) -> Rig {
    let mut r = Rig::new(f, d.0, d.1, 1.0);
    turn(&mut r, d);
    r
}
fn desk(r: &Rig) -> Desktop {
    r.svc.snapshot().state.settings.desktop
}
fn set(r: &mut Rig, f: impl FnOnce(&mut Desktop)) {
    r.svc.update(|s| f(&mut s.settings.desktop));
    show(r);
}
fn show(r: &mut Rig) {
    r.settle();
    r.settle();
    r.frames(vec![], 1);
}
/// The part of the display that belongs to the desktop, without system bars and taskbar.
fn room(r: &Rig, d: (i32, i32)) -> R {
    // The taskbar is as tall as the app draws it, with names under the icons on a phone when they are on.
    let (w, h) = (d.0 as f32, d.1 as f32);
    let s = &r.app.snap.state.settings.desktop;
    let single = (w - r.app.insets[1] - r.app.insets[3]) < if d.0 > d.1 { 480.0 } else { 600.0 };
    let bar = h - 20.0 - crate::desktop::bar_height(s, single, d.1 < 480);
    let left = if d.0 > d.1 { 44.0 } else { 0.0 };
    assert!(r.app.kb == 0.0);
    R { x: left, y: 44.0, w: w - left, h: bar - 44.0 }
}
fn inside(a: &R, b: &R) -> bool {
    a.x >= b.x - 0.6 && a.y >= b.y - 0.6 && a.right() <= b.right() + 0.6 && a.bottom() <= b.bottom() + 0.6
}
fn meet(a: &R, b: &R) -> bool {
    let i = a.intersect(b);
    i.w > 0.6 && i.h > 0.6
}
fn has(r: &Rig, text: &str) -> bool {
    r.find(text, |_| true).is_some()
}
fn tap(r: &mut Rig, at: (f32, f32)) {
    r.tap(at.0, at.1);
    show(r);
}
/// Chooses an entry of the open menu.
fn choose(r: &mut Rig, name: &str) {
    let at = r.mark(name, |_| true);
    tap(r, (at.0 + 12.0, at.1));
}
fn hold(r: &mut Rig, at: (f32, f32)) {
    r.hold(at.0, at.1);
    r.touch(P::Up, at.0, at.1);
    show(r);
}
const PAGES: [Page; 6] = [Page::Apps, Page::Add, Page::Runtime, Page::Files, Page::Settings, Page::Diagnostics];

#[test]
fn icons_dashboard_and_taskbar_never_overlap() {
    for d in [TALL, WIDE, (360, 640), (640, 360), (800, 1280), (1280, 800)] {
        for apps in [0, 3, 40] {
            for (size, spacing) in [(IconSize::Small, IconSpacing::Compact), (IconSize::Medium, IconSpacing::Normal), (IconSize::Large, IconSpacing::Wide)] {
                for side in [DashSide::After, DashSide::Before] {
                    let mut r = phone(Fixture::Empty, d);
                    r.svc.update(|s| {
                        s.apps = (0..apps).map(|i| App { id: format!("p{i}"), name: format!("Program {i}"), added: i, ..App::default() }).collect();
                        (s.settings.desktop.icon_size, s.settings.desktop.spacing, s.settings.desktop.side) = (size, spacing, side);
                    });
                    show(&mut r);
                    let room = room(&r, d);
                    let hits: Vec<R> = r.app.hits().into_iter().filter(|h| h.y < room.bottom() - 1.0).collect();
                    let at = format!("{d:?} {apps} {size:?} {side:?}");
                    assert!(hits.len() >= 4, "{at}");
                    for h in &hits {
                        assert!(inside(h, &room), "{at}: {h:?} leaves {room:?}");
                    }
                    // Icons are cells of one size; the Dashboard's heading is the wide one with its two buttons.
                    let is = [40.0, 48.0, 60.0][size as usize];
                    // A row at the bottom of the desktop may be cut by the taskbar, and is still an icon.
                    let icon = |h: &&R| h.h > is - 4.0 && h.w < 160.0 && h.h < 130.0 && h.w > is;
                    // One control can register the same place twice; that is one button, not two overlapping ones.
                    let mut cells: Vec<&R> = Vec::new();
                    for h in hits.iter().filter(icon) {
                        if !cells.iter().any(|c| (c.x, c.y, c.w, c.h) == (h.x, h.y, h.w, h.h)) {
                            cells.push(h);
                        }
                    }
                    assert!(cells.len() >= 4, "{at}: {hits:?}");
                    for (i, a) in cells.iter().enumerate() {
                        assert!(!cells[..i].iter().any(|b| meet(a, b)), "{at}: icons overlap {a:?} {:?}", cells[..i].iter().filter(|b| meet(a, b)).collect::<Vec<_>>());
                    }
                    if let Some((x, y)) = r.find("Dashboard", |_| true) {
                        let head = R { x: x - 1.0, y: y - 8.0, w: 120.0, h: 16.0 };
                        assert!(!cells.iter().any(|c| meet(c, &head)), "{at}: icons lie on the Dashboard");
                    } else {
                        assert!(apps > 3 && d.0 < d.1, "{at}: the Dashboard is only below the display when many icons are above it");
                    }
                }
            }
        }
    }
}
#[test]
fn every_shortcut_can_be_reached_by_scrolling() {
    for d in [TALL, WIDE] {
        let mut r = phone(Fixture::Empty, d);
        r.svc.update(|s| s.apps = (0..60).map(|i| App { id: format!("p{i}"), name: format!("Q{i}"), added: 100 - i, ..App::default() }).collect());
        show(&mut r);
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..40 {
            seen.extend(r.app.marks().into_iter().map(|m| m.0).filter(|m| (m.starts_with('Q') && m.len() > 1) || m == "Add app"));
            r.touch(P::Down, 150.0, 250.0);
            for y in [220.0, 180.0, 140.0] {
                r.touch(P::Move, 150.0, y);
            }
            r.frames(vec![], 6);
            r.touch(P::Up, 150.0, 140.0);
            r.settle();
        }
        assert_eq!(seen.len(), 61, "{d:?}: {seen:?}");
    }
}
#[test]
fn windows_stay_between_status_bar_and_taskbar() {
    for d in [TALL, WIDE, (360, 640), (640, 360), (1280, 800)] {
        for p in PAGES {
            for max in [false, true] {
                let mut r = phone(Fixture::Full, d);
                r.app.go(p.clone());
                show(&mut r);
                r.app.wins.iter_mut().for_each(|w| w.max = max);
                show(&mut r);
                let (room, w) = (room(&r, d), r.app.win.unwrap());
                assert!(inside(&w, &room), "{p:?} on {d:?}: {w:?} leaves {room:?}");
                if max {
                    assert_eq!((w.x, w.y, w.w, w.h), (room.x, room.y, room.w, room.h));
                }
                for b in r.app.hits().iter().filter(|h| h.y < room.bottom() - 1.0 && meet(h, &w)) {
                    assert!(inside(b, &w) || !r.app.single, "{p:?} on {d:?}: {b:?} is outside of {w:?}");
                }
                // The three buttons are complete and can be tapped.
                let close = r.icon("close", |a| a.y < w.y + 40.0 && a.x > w.right() - 44.0);
                tap(&mut r, close);
                assert_eq!((r.app.page.clone(), r.app.wins.len()), (Page::Home, 0));
            }
        }
    }
}
/// The last line of every page can be scrolled above the taskbar.
#[test]
fn the_end_of_every_page_can_be_reached() {
    for d in [TALL, WIDE] {
        for (p, last) in [(Page::Runtime, "Add a component"), (Page::Settings, "About WinOS"), (Page::Files, "notes.txt"), (Page::Apps, "Faved")] {
            let mut r = phone(Fixture::Full, d);
            r.app.go(p.clone());
            show(&mut r);
            let w = r.app.win.unwrap();
            let x = w.x + 60.0;
            for _ in 0..14 {
                r.touch(P::Down, x, w.bottom() - 30.0);
                for i in 1..6 {
                    r.touch(P::Move, x, w.bottom() - 30.0 - i as f32 * 36.0);
                }
                r.frames(vec![], 6);
                r.touch(P::Up, x, w.bottom() - 210.0);
                r.settle();
            }
            show(&mut r);
            let y = r.mark(last, |_| true).1;
            assert!(y < w.bottom() - 10.0 && y > w.y, "{p:?} on {d:?}: {last} ends at {y} in {w:?}");
        }
    }
}
#[test]
fn turning_the_phone_keeps_windows_pages_and_choices() {
    for start in [TALL, WIDE] {
        let other = if start == TALL { WIDE } else { TALL };
        let mut r = phone(Fixture::Full, start);
        r.app.open_section(3);
        show(&mut r);
        r.app.show(&Page::Files);
        r.app.file_tab = 3;
        show(&mut r);
        r.app.go(Page::Apps);
        r.app.search = "alp".into();
        show(&mut r);
        let files = Page::Files;
        let before = desk(&r);
        for d in [other, start, other, start] {
            turn(&mut r, d);
            let list: Vec<&'static str> = r.app.wins.iter().map(|w| page_key(&w.page)).collect();
            assert_eq!(list, ["settings", "files", "apps"], "no window is lost or doubled");
            assert_eq!((&r.app.page, r.app.section, r.app.settings_open, r.app.file_tab, r.app.search.as_str()), (&Page::Apps, 3, true, 3, "alp"));
            let room = room(&r, d);
            assert_eq!(r.app.rects.len(), if d == WIDE { 3 } else { 1 });
            assert!(r.app.rects.iter().all(|w| inside(&w.1, &room)), "{:?}", r.app.rects);
        }
        assert_eq!(desk(&r), before);
        assert!(r.app.wins.iter().any(|w| w.page == files));
    }
}
#[test]
fn minimized_and_maximized_windows_survive_turning() {
    let mut r = phone(Fixture::Full, TALL);
    r.app.go(Page::Files);
    show(&mut r);
    let w = r.app.win.unwrap();
    tap(&mut r, (w.right() - 2.0 - 44.0 * 1.5, w.y + 20.0));
    assert!(r.app.wins[0].max);
    turn(&mut r, WIDE);
    assert_eq!(r.app.win.unwrap().w, 850.0);
    let w = r.app.win.unwrap();
    tap(&mut r, (w.right() - 44.0 * 2.5, w.y + 18.0));
    assert!(r.app.wins[0].min && r.app.page == Page::Home);
    turn(&mut r, TALL);
    assert!(r.app.wins[0].min && r.app.wins[0].max && r.app.win.is_none());
    let files = r.app.marks().len();
    assert!(files > 0);
    r.app.show(&Page::Files);
    show(&mut r);
    assert_eq!(r.app.win.unwrap(), room(&r, TALL));
}
#[test]
fn the_dashboard_stays_hidden_or_collapsed_when_the_phone_turns() {
    let mut r = phone(Fixture::Empty, TALL);
    assert!(has(&r, "Dashboard") && has(&r, "Storage"));
    set(&mut r, |d| d.dashboard = false);
    for d in [WIDE, TALL] {
        turn(&mut r, d);
        assert!(!has(&r, "Dashboard") && !has(&r, "Storage") && has(&r, "Files"), "{d:?}");
    }
    set(&mut r, |d| (d.dashboard, d.collapsed) = (true, true));
    turn(&mut r, WIDE);
    assert!(!has(&r, "Storage"));
    // The button at the edge opens it again.
    let at = r.icon("speed", |a| a.x > 700.0);
    tap(&mut r, at);
    assert!(!desk(&r).collapsed && has(&r, "Storage"));
}
#[test]
fn windows_can_be_moved_sized_and_stacked_in_landscape() {
    let mut r = phone(Fixture::Full, WIDE);
    r.app.go(Page::Files);
    show(&mut r);
    let a = r.app.win.unwrap();
    let drag = |r: &mut Rig, from: (f32, f32), to: (f32, f32)| {
        r.touch(P::Down, from.0, from.1);
        // Real fingers start slowly; the first few dp only decide that this is a drag.
        for f in [0.06, 0.25, 0.5, 0.75, 1.0] {
            r.touch(P::Move, from.0 + (to.0 - from.0) * f, from.1 + (to.1 - from.1) * f);
        }
        r.touch(P::Up, to.0, to.1);
        show(r);
    };
    drag(&mut r, (a.right() - 8.0, a.bottom() - 8.0), (a.right() - 200.0, a.bottom() - 60.0));
    let b = r.app.win.unwrap();
    assert!((a.w - b.w - 192.0).abs() < 14.0 && (a.h - b.h - 52.0).abs() < 14.0 && (b.x, b.y) == (a.x, a.y), "{a:?} {b:?}");
    drag(&mut r, (b.right() - 8.0, b.bottom() - 8.0), (0.0, 0.0));
    let c = r.app.win.unwrap();
    assert!((c.w - 340.0).abs() < 1.0 && (c.h - 200.0).abs() < 1.0, "never smaller than the minimum: {c:?}");
    drag(&mut r, (c.x + 60.0, c.y + 15.0), (880.0, 380.0));
    let e = r.app.win.unwrap();
    assert!(inside(&e, &room(&r, WIDE)) && e.x > c.x + 50.0, "{e:?}");
    drag(&mut r, (e.x + 60.0, e.y + 15.0), (e.x + 60.0 - 300.0, e.y - 100.0));
    // A second window; a tap on the first brings it to the front and works there at once.
    r.app.go(Page::Diagnostics);
    show(&mut r);
    assert_eq!(r.app.rects.len(), 2);
    let (first, second) = (r.app.rects[0].1, r.app.rects[1].1);
    drag(&mut r, (second.right() - 8.0, second.bottom() - 8.0), (second.x + 300.0, second.bottom() - 90.0));
    let second = r.app.rects[1].1;
    let spot = [(first.x + 20.0, first.bottom() - 12.0), (first.right() - 20.0, first.bottom() - 12.0), (first.right() - 20.0, first.y + 60.0)];
    let free = spot.into_iter().find(|(x, y)| !second.contains(*x, *y)).expect("a part of the first window can be seen");
    tap(&mut r, free);
    assert_eq!((r.app.page.clone(), r.app.wins.len()), (Page::Files, 2));
    assert_eq!(group(&r.app.rects[1].0), &Page::Files);
    // Closing it shows the other one.
    r.frames(vec![HostEvent::Back], 1);
    show(&mut r);
    assert_eq!((r.app.page.clone(), r.app.wins.len()), (Page::Diagnostics, 1));
}
#[test]
fn dashboard_sections_can_be_switched_one_by_one() {
    for d in [TALL, WIDE] {
        let mut r = phone(Fixture::Empty, d);
        let texts = ["Add your first Windows app", "Wine 10.10", "3D graphics", "Storage"];
        assert!(texts.iter().all(|t| has(&r, t)), "{d:?}");
        let all: [fn(&mut Desktop); 4] = [|d| d.add_card = false, |d| d.wine = false, |d| d.graphics = false, |d| d.storage = false];
        for (i, f) in all.into_iter().enumerate() {
            set(&mut r, f);
            for (j, t) in texts.iter().enumerate() {
                assert_eq!(has(&r, t), j > i, "{t} after step {i}");
            }
        }
    }
}
#[test]
fn the_introduction_goes_when_it_is_closed_or_an_app_arrives() {
    let intro = "Add your first Windows app";
    let mut r = phone(Fixture::Empty, TALL);
    let at = r.icon("close", |_| true);
    tap(&mut r, at);
    assert!(!has(&r, intro) && !desk(&r).add_card);
    // It stays away after a restart, which reads the state from the disk.
    let again = crate::App::new(reopen(&r), TALL.0, TALL.1, 1.0, None);
    assert!(!again.snap.state.settings.desktop.add_card);
    let mut r = phone(Fixture::Empty, TALL);
    r.svc.update(|s| s.apps.push(App { id: "a".into(), name: "Mine".into(), ..App::default() }));
    show(&mut r);
    assert!(!has(&r, intro) && has(&r, "Mine"));
}
/// A second service on the same folder, as after a restart of WinOS.
fn reopen(r: &Rig) -> std::sync::Arc<winos_runtime::Service> {
    let d = r.svc.paths.files.clone();
    let none = winos_runtime::core::assets::Assets::dir(d.join("none"));
    winos_runtime::Service::new(d, none, std::sync::Arc::new(winos_runtime::audio::NullOutput), Default::default())
}
#[test]
fn every_entry_of_a_shortcut_menu_works_and_keeps_the_program() {
    for d in [TALL, WIDE] {
        let mut r = phone(Fixture::Full, d);
        let file = r.svc.paths.prefix("main").join("drive_c/app/Alpha.exe");
        let apps = r.svc.snapshot().state.apps;
        let open = |r: &mut Rig, name: &str| {
            // The desktop is drawn before the Dashboard, so the first mark is the icon's.
            let at = r.app.marks().into_iter().find(|m| m.0 == name).unwrap().1.center();
            hold(r, (at.0, at.1 - 30.0));
            let menu = r.app.ui_state().1.unwrap_or_else(|| panic!("no menu for {name}"));
            assert_eq!(menu.len(), 6, "{menu:?}");
        };
        // The white label is drawn last, after its dark outline; its x is the left end of the text.
        open(&mut r, "Alpha");
        choose(&mut r, "Pin to taskbar");
        assert!(desk(&r).pins.contains(&"app:alpha".into()));
        open(&mut r, "Alpha");
        choose(&mut r, "Unpin from taskbar");
        assert!(!desk(&r).pins.contains(&"app:alpha".into()));
        open(&mut r, "Alpha");
        choose(&mut r, "Rename");
        assert!(matches!(&r.app.dialog, Some(Dialog::RenameShortcut { key, .. }) if key == "app:alpha"));
        let field = r.mark("Alpha", |_| true);
        tap(&mut r, (field.0 + 40.0, field.1));
        r.frames(vec![HostEvent::Text(" two".into())], 1);
        let save = r.mark("Save", |_| true);
        tap(&mut r, save);
        assert!(has(&r, "Alpha two"));
        open(&mut r, "Alpha two");
        choose(&mut r, "Properties");
        assert!(matches!(&r.app.dialog, Some(Dialog::Properties { body, .. }) if body.contains("C:\\app\\Alpha.exe")));
        r.frames(vec![HostEvent::Back], 1);
        show(&mut r);
        open(&mut r, "Alpha two");
        choose(&mut r, "Hide from desktop");
        assert!(desk(&r).hidden == ["app:alpha"] && !has(&r, "Alpha two"));
        set(&mut r, |x| x.hide("app:alpha", false));
        open(&mut r, "Alpha two");
        choose(&mut r, "Remove shortcut");
        assert!(desk(&r).removed.contains(&"app:alpha".into()));
        assert!(file.exists(), "the program's file is never touched");
        assert_eq!(r.svc.snapshot().state.apps, apps, "nor is the library");
        assert!(r.svc.snapshot().job.is_none());
    }
}
#[test]
fn a_shortcut_moves_with_the_finger_and_stays_there() {
    for d in [TALL, WIDE] {
        let mut r = phone(Fixture::Empty, d);
        let at = |r: &Rig, n: &str| r.mark(n, |a| a.y < d.1 as f32 - 80.0);
        let (from, to) = (at(&r, "Add app"), at(&r, "Files"));
        r.hold(from.0 + 10.0, from.1 - 30.0);
        for i in 1..=6 {
            let f = i as f32 / 6.0;
            r.touch(P::Move, from.0 + 10.0 + (to.0 - from.0) * f, from.1 - 30.0 + (to.1 - from.1) * f);
        }
        assert!(r.app.ui_state().1.is_none(), "moving closes the menu");
        r.touch(P::Up, to.0 + 10.0, to.1 - 30.0);
        show(&mut r);
        assert_eq!(desk(&r).order[..2], ["add", "files"], "{d:?}");
        assert!(r.app.page == Page::Home && r.app.take_cmds().iter().all(|c| !matches!(c, HostCmd::PickFile(_))), "nothing was opened");
        let kept = crate::App::new(reopen(&r), 400, 800, 1.0, None);
        assert_eq!(kept.snap.state.settings.desktop, desk(&r), "after a restart too");
    }
}
#[test]
fn the_desktop_menu_brings_a_hidden_dashboard_back() {
    let mut r = phone(Fixture::Empty, TALL);
    set(&mut r, |d| (d.dashboard, d.icons) = (false, false));
    hold(&mut r, (200.0, 500.0));
    choose(&mut r, "Show Dashboard");
    assert!(desk(&r).dashboard && has(&r, "Dashboard"));
    hold(&mut r, (200.0, 700.0));
    choose(&mut r, "Manage shortcuts");
    assert_eq!((r.app.page.clone(), r.app.section, r.app.settings_open, r.app.desk_tab), (Page::Settings, DESKTOP, true, 0));
}
/// Names of the pages whose taskbar buttons can be tapped, found by tapping them.
#[test]
fn the_taskbar_shows_icons_or_icons_with_names_and_every_button_works() {
    let names = ["Apps", "Add app", "Files", "Settings", "Runtime", "Diagnostics"];
    for d in [TALL, WIDE, (360, 640), (320, 560), (1280, 800)] {
        for size in [IconSize::Small, IconSize::Medium, IconSize::Large] {
            for labels in [false, true] {
                let mut r = phone(Fixture::Empty, d);
                set(&mut r, |x| (x.icons, x.dashboard, x.labels, x.bar_size) = (false, false, labels, size));
                let bar = d.1 as f32 - 20.0 - 70.0;
                let hits: Vec<R> = r.app.hits().into_iter().filter(|h| h.y > bar).collect();
                let at = format!("{d:?} {size:?} names {labels}: {hits:?}");
                assert!(hits.len() >= 5, "{at}");
                for (i, a) in hits.iter().enumerate() {
                    assert!(a.x >= 0.0 && a.right() <= d.0 as f32 && a.bottom() <= d.1 as f32 - 19.0 && a.w >= 38.0 && a.h >= 40.0, "{at}");
                    assert!(!hits[..i].iter().any(|b| meet(a, b)), "{at}: buttons overlap");
                }
                let shown = names.iter().filter(|n| has(&r, n)).count();
                assert_eq!(shown > 0, labels, "{at}");
                if labels && d.0 > 800 {
                    assert_eq!(shown, 6, "{at}");
                }
                // Start, Search and More keep their names beside the icons on a wide display.
                if labels && d.0 > 800 {
                    assert!(has(&r, "Start"), "{at}: no Start");
                    // The search field shrinks to its icon when the names need the room.
                    assert!(has(&r, "Search") || r.find("#search", |a| a.y > bar).is_some(), "{at}: no search");
                    if r.find("#more", |a| a.y > bar).is_some() {
                        assert!(has(&r, "More"), "{at}");
                    }
                }
                // Every section opens, from its button or from the menu for the rest.
                for (key, name) in SECTIONS.iter().zip(names) {
                    let icon = ["apps", "add", "folder", "settings", "runtime", "pulse"][SECTIONS.iter().position(|s| s == key).unwrap()];
                    let direct = r.find(&format!("#{icon}"), |a| a.y > bar);
                    if let Some(p) = direct {
                        tap(&mut r, p);
                    } else {
                        // Files is a drawn folder without an icon, so its button is left of Settings.
                        let more = r.find("#more", |a| a.y > bar);
                        let inside = more.is_some_and(|m| {
                            tap(&mut r, m);
                            let listed = r.app.ui_state().1.is_some_and(|l| l.iter().any(|n| n == name));
                            if listed {
                                choose(&mut r, name);
                            } else {
                                r.frames(vec![HostEvent::Back], 1);
                                show(&mut r);
                            }
                            listed
                        });
                        if !inside {
                            assert_eq!(*key, "files", "{at}: {name} cannot be reached");
                            let add = r.find("#add", |a| a.y > bar).unwrap().0;
                            let next = r.app.hits().into_iter().filter(|h| h.y > bar && h.x > add).min_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
                            tap(&mut r, next.center());
                        }
                    }
                    assert_eq!(page_key(&r.app.page), *key, "{at}");
                    let p = r.app.page.clone();
                    let ui_close = |r: &mut Rig| {
                        r.app.wins.clear();
                        r.app.back.clear();
                        r.app.page = Page::Home;
                        show(r);
                    };
                    assert_eq!(p, r.app.wins.last().unwrap().page);
                    ui_close(&mut r);
                }
            }
        }
    }
}
#[test]
fn pins_change_the_taskbar_and_a_long_press_names_a_button() {
    let mut r = phone(Fixture::Full, WIDE);
    set(&mut r, |d| (d.icons, d.dashboard) = (false, false));
    let long = "A program with a very long name that does not fit";
    r.svc.update(|s| s.app_mut("alpha").unwrap().name = long.into());
    set(&mut r, |d| {
        d.pin("diagnostics", false);
        d.pin("app:alpha", true);
        d.labels = true;
    });
    let bar = 393.0 - 66.0;
    assert!(r.find("#pulse", |a| a.y > bar).is_none(), "Diagnostics is not pinned");
    let cut = r.app.marks().into_iter().find(|m| m.1.y > bar && m.0.starts_with("A program")).expect("the program has a button");
    assert!(cut.0 != long && cut.0.ends_with('…'), "{cut:?}");
    hold(&mut r, (cut.1.x + 5.0, cut.1.y + 5.0));
    assert!(has(&r, long) || r.app.marks().iter().filter(|m| m.0.starts_with("A program with a very")).count() > 1, "the menu has the longer name");
    r.frames(vec![HostEvent::Back], 1);
    // An open section without a pin has a button while it is open.
    r.app.go(Page::Diagnostics);
    show(&mut r);
    assert!(r.find("#pulse", |a| a.y > bar).is_some());
}
#[test]
fn the_keyboard_never_hides_the_field_that_is_being_filled() {
    for (d, kb) in [(TALL, 320.0), (WIDE, 252.0)] {
        let end = d.1 as f32 - kb;
        // The Start menu.
        let mut r = phone(Fixture::Full, d);
        r.app.dialog = Some(Dialog::Start);
        show(&mut r);
        let at = r.mark("Search apps, settings and tools", |_| true);
        tap(&mut r, at);
        r.frames(vec![HostEvent::KeyboardHeight(kb)], 1);
        show(&mut r);
        r.frames(vec![HostEvent::Text("alp".into())], 1);
        show(&mut r);
        let (field, found) = (r.mark("alp", |_| true), r.mark("Alpha", |a| a.y > 44.0));
        assert!(field.1 > 44.0 && found.1 > field.1 + 14.0 && found.1 + 8.0 < end, "{d:?}: {field:?} {found:?}");
        assert!(!has(&r, "WinOS") || d == TALL, "nothing is drawn over the search");
        tap(&mut r, (found.0 + 10.0, found.1));
        assert_eq!(r.app.page, Page::App("alpha".into()));
        // A field in a page, far below the part that stays visible.
        let mut r = phone(Fixture::Full, d);
        r.app.go(Page::App("alpha".into()));
        show(&mut r);
        for _ in 0..12 {
            if r.find("None", |a| a.y < r.app.win.unwrap().bottom() - 20.0).is_some() {
                break;
            }
            r.touch(P::Down, d.0 as f32 / 2.0, 250.0);
            r.touch(P::Move, d.0 as f32 / 2.0, 235.0);
            r.touch(P::Move, d.0 as f32 / 2.0, 190.0);
            r.frames(vec![], 5);
            r.touch(P::Up, d.0 as f32 / 2.0, 190.0);
            show(&mut r);
        }
        let at = r.mark("None", |_| true);
        tap(&mut r, (at.0 + 10.0, at.1));
        r.frames(vec![HostEvent::KeyboardHeight(kb)], 1);
        show(&mut r);
        r.frames(vec![HostEvent::Text("-x".into())], 1);
        show(&mut r);
        let y = r.mark("-x", |_| true).1;
        assert!(y > 48.0 && y + 10.0 < end, "{d:?}: the field is at {y}");
        assert_eq!(r.svc.snapshot().state.app("alpha").unwrap().args, "-x");
        // Dialogs with fields: everything needed is in view.
        for dialog in 0..3 {
            let mut r = phone(Fixture::Full, d);
            r.app.dialog = Some(match dialog {
                0 => Dialog::Rename { id: "alpha".into(), name: "Zed".into() },
                1 => Dialog::RenameShortcut { key: "files".into(), name: "Zed".into() },
                _ => Dialog::NewEnv("Zed".into()),
            });
            r.frames(vec![HostEvent::KeyboardHeight(kb)], 1);
            show(&mut r);
            for b in r.app.hits() {
                assert!(b.y >= 44.0 && b.bottom() <= end, "{d:?} dialog {dialog}: {b:?} is below the keyboard");
            }
            assert!(has(&r, "Cancel"));
        }
    }
}
#[test]
fn all_desktop_settings_can_be_changed_and_restored() {
    for d in [TALL, WIDE] {
        let mut r = phone(Fixture::Full, d);
        r.app.open_section(DESKTOP);
        show(&mut r);
        for (tab, rows) in [(0, vec!["Show desktop icons"]), (1, vec!["Collapse Dashboard", "Show Dashboard"]), (2, vec!["Show names", "Mark open windows"])] {
            r.app.desk_tab = tab;
            show(&mut r);
            for row in rows {
                let old = desk(&r);
                let w = r.app.win.unwrap();
                for _ in 0..6 {
                    if r.find(row, |a| a.y > w.y + 40.0 && a.bottom() < w.bottom() - 12.0).is_some() {
                        break;
                    }
                    r.frames(vec![HostEvent::Wheel(-1.0)], 1);
                    show(&mut r);
                }
                let at = r.mark(row, |_| true);
                tap(&mut r, (at.0 + 5.0, at.1));
                assert_ne!(desk(&r), old, "{row} changes nothing");
            }
        }
        let now = desk(&r);
        assert!(!now.icons && !now.dashboard && now.collapsed && !now.labels && !now.marks);
        r.app.desk_tab = 3;
        r.app.dialog = Some(Dialog::Confirm { title: String::new(), body: String::new(), yes: "Yes".into(), act: crate::app::Act::RestoreDesktop(true) });
        show(&mut r);
        let yes = r.mark("Yes", |_| true);
        tap(&mut r, yes);
        assert_eq!(desk(&r), Desktop::default());
        assert_eq!(r.svc.snapshot().state.apps.len(), 4);
    }
}
#[test]
fn a_fixed_layout_and_maximized_windows_are_respected() {
    let mut r = phone(Fixture::Empty, WIDE);
    let side = r.mark("Dashboard", |_| true).0;
    assert!(side > 500.0, "beside the icons");
    set(&mut r, |d| d.layout = DeskLayout::Portrait);
    assert!(r.mark("Dashboard", |_| true).0 < 120.0, "below the icons");
    set(&mut r, |d| (d.layout, d.windows) = (DeskLayout::Auto, WindowFit::Full));
    r.app.go(Page::Files);
    show(&mut r);
    assert_eq!(r.app.win.unwrap(), room(&r, WIDE));
    // In a forced landscape layout on an upright phone nothing leaves the display either.
    let mut r = phone(Fixture::Full, TALL);
    set(&mut r, |d| d.layout = DeskLayout::Landscape);
    let room = room(&r, TALL);
    assert!(r.app.hits().iter().filter(|h| h.y < room.bottom() - 1.0).all(|h| inside(h, &room)));
}

/// Screen size in Settings > Graphics: Native stores 0 x 0, a preset stores its size, and Custom is kept while it is chosen.
#[test]
fn screen_size_modes_change_the_saved_size() {
    let mut r = phone(Fixture::Full, TALL);
    r.app.open_section(3);
    show(&mut r);
    assert!(has(&r, "Screen size"), "the Graphics row is on the page");
    // Preset is the default, so its name is on the mode control.
    let at = r.mark("Preset", |_| true);
    tap(&mut r, at);
    choose(&mut r, "Native");
    let run = |r: &Rig| r.svc.snapshot().state.settings.run;
    assert_eq!((run(&r).width, run(&r).height), (0, 0), "Native is stored as 0 x 0");
    r.svc.set_display(2400, 1080);
    show(&mut r);
    assert!(has(&r, "The program starts at 2400 × 1080. The picture is") && has(&r, "This phone's screen, 2400 × 1080"), "Native shows the phone's own size");
    let at = r.mark("Native", |_| true);
    tap(&mut r, at);
    choose(&mut r, "Custom");
    assert!(has(&r, "Type your own width and height"), "Custom shows its own rows");
    assert_eq!((run(&r).width, run(&r).height), (1280, 720), "Custom starts from a usable size");
    let at = r.mark("Custom", |_| true);
    tap(&mut r, at);
    choose(&mut r, "Preset");
    assert_eq!((run(&r).width, run(&r).height), (1280, 720));
    assert!(has(&r, "1280 × 720"), "the preset list shows its size again");
}
