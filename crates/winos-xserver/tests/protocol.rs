//! Talks to the server through x11rb, an independent implementation of the protocol.
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;
use winos_xserver::{Input, Rect, XServer};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::xproto::*;
use x11rb::protocol::{present, xinput, Event};
use x11rb::rust_connection::{DefaultStream, RustConnection};
use x11rb::wrapper::ConnectionExt as _;

struct Env {
    dir: PathBuf,
    x: Option<XServer>,
}
impl Env {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("winos-x-{name}-{}", std::process::id()));
        let x = XServer::start(&dir.join("X0"), &dir.join("SM0"), 640, 480).unwrap();
        Self { dir, x: Some(x) }
    }
    fn x(&self) -> &XServer {
        self.x.as_ref().unwrap()
    }
    fn raw(&self) -> UnixStream {
        UnixStream::connect(self.dir.join("X0")).unwrap()
    }
    fn connect(&self) -> RustConnection {
        let (s, _) = DefaultStream::from_unix_stream(self.raw()).unwrap();
        RustConnection::connect_to_stream(s, 0).unwrap()
    }
    /// Waits until the pixel has the colour.
    fn pixel(&self, x: i32, y: i32, want: u32) {
        for _ in 0..100 {
            if let Some((_, true)) = self.x().with_frame(0, Duration::from_millis(20), |f| f.px[(y * f.w + x) as usize] == want) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let got = self.x().with_frame(0, Duration::ZERO, |f| f.px[(y * f.w + x) as usize]);
        panic!("pixel {x},{y}: want {want:#x}, got {got:x?}");
    }
}
impl Drop for Env {
    fn drop(&mut self) {
        self.x = None;
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
fn window(c: &RustConnection, parent: Window, r: Rect, mask: EventMask) -> Window {
    let id = c.generate_id().unwrap();
    let aux = CreateWindowAux::new().event_mask(mask).background_pixel(0x102030);
    c.create_window(24, id, parent, r.x as i16, r.y as i16, r.w as u16, r.h as u16, 0, WindowClass::INPUT_OUTPUT, 0, &aux).unwrap().check().unwrap();
    c.map_window(id).unwrap().check().unwrap();
    id
}
fn wait(c: &RustConnection, mut f: impl FnMut(&Event) -> bool) -> Event {
    for _ in 0..200 {
        while let Some(e) = c.poll_for_event().unwrap() {
            if f(&e) {
                return e;
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("event did not arrive");
}

#[test]
fn backdrop_shows_through_and_windows_still_paint_over_it() {
    let e = Env::new("backdrop");
    let c = e.connect();
    let root = c.setup().roots[0].root;
    // A small window leaves most of the 640x480 screen uncovered.
    let w = window(&c, root, Rect::new(10, 10, 50, 50), EventMask::NO_EVENT);
    // The window's own background still paints normally over the backdrop.
    e.pixel(20, 20, 0x102030);
    // Far from any window, two points should show the colorful backdrop, not the
    // flat dark fill it replaced, and it should vary across the screen.
    let top_left = e.x().with_frame(0, Duration::ZERO, |f| f.px[(200 * f.w + 200) as usize]).unwrap().1;
    let bottom_right = e.x().with_frame(0, Duration::ZERO, |f| f.px[(470 * f.w + 630) as usize]).unwrap().1;
    assert_ne!(top_left, 0x1b_1f_27, "the plain dark fill should be gone");
    assert_ne!(bottom_right, 0x1b_1f_27, "the plain dark fill should be gone");
    assert_ne!(top_left, bottom_right, "the backdrop should vary across the screen");
    c.destroy_window(w).unwrap().check().unwrap();
}

#[test]
fn drawing_and_stacking() {
    let e = Env::new("draw");
    let c = e.connect();
    let root = c.setup().roots[0].root;
    let a = window(&c, root, Rect::new(10, 10, 100, 100), EventMask::NO_EVENT);
    let b = window(&c, root, Rect::new(50, 50, 100, 100), EventMask::NO_EVENT);
    let gc = c.generate_id().unwrap();
    c.create_gc(gc, a, &CreateGCAux::new().foreground(0xff0000)).unwrap().check().unwrap();
    c.poly_fill_rectangle(a, gc, &[Rectangle { x: 0, y: 0, width: 100, height: 100 }]).unwrap().check().unwrap();
    let px: Vec<u8> = 0x00ff00u32.to_le_bytes().repeat(16);
    c.put_image(ImageFormat::Z_PIXMAP, b, gc, 4, 4, 10, 10, 0, 24, &px).unwrap().check().unwrap();
    e.pixel(20, 20, 0xff0000);
    e.pixel(61, 61, 0x00ff00);
    e.pixel(70, 70, 0x102030);
    c.configure_window(a, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE)).unwrap().check().unwrap();
    e.pixel(61, 61, 0xff0000);
    let i = c.get_image(ImageFormat::Z_PIXMAP, b, 10, 10, 1, 1, !0).unwrap().reply().unwrap();
    assert_eq!(i.data, 0x00ff00u32.to_le_bytes());
    c.destroy_window(a).unwrap().check().unwrap();
    e.pixel(61, 61, 0x00ff00);
}

#[test]
fn input_reaches_the_window_under_the_pointer() {
    let e = Env::new("input");
    let c = e.connect();
    let root = c.setup().roots[0].root;
    let m = EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::KEY_PRESS | EventMask::POINTER_MOTION;
    let w = window(&c, root, Rect::new(100, 100, 200, 100), m);
    c.set_input_focus(InputFocus::PARENT, w, x11rb::CURRENT_TIME).unwrap().check().unwrap();
    e.x().input(Input::Move(150, 120));
    e.x().input(Input::Button(1, true));
    e.x().input(Input::Button(1, false));
    let Event::ButtonPress(p) = wait(&c, |e| matches!(e, Event::ButtonPress(_))) else { unreachable!() };
    assert_eq!((p.event, p.detail, p.event_x, p.event_y, p.root_x), (w, 1, 50, 20, 150));
    let Event::ButtonRelease(r) = wait(&c, |e| matches!(e, Event::ButtonRelease(_))) else { unreachable!() };
    assert!(r.state.contains(KeyButMask::BUTTON1));
    e.x().input(Input::Char('A'));
    let Event::KeyPress(k) = wait(&c, |e| matches!(e, Event::KeyPress(k) if k.detail == 38)) else { unreachable!() };
    assert!(k.state.contains(KeyButMask::SHIFT));
    // Characters outside the US layout get a spare key and a mapping notification.
    e.x().input(Input::Char('न'));
    let Event::MappingNotify(n) = wait(&c, |e| matches!(e, Event::MappingNotify(_))) else { unreachable!() };
    let map = c.get_keyboard_mapping(n.first_keycode, 1).unwrap().reply().unwrap();
    assert_eq!(map.keysyms[0], 0x0100_0000 | 'न' as u32);
}

#[test]
fn raw_motion_is_reported_for_mouse_look() {
    use xinput::ConnectionExt;
    let e = Env::new("raw");
    let c = e.connect();
    let root = c.setup().roots[0].root;
    assert_eq!(c.xinput_xi_query_version(2, 2).unwrap().reply().unwrap().major_version, 2);
    assert!(!c.xinput_xi_query_device(xinput::Device::ALL).unwrap().reply().unwrap().infos.is_empty());
    let mask = xinput::EventMask { deviceid: 1, mask: vec![xinput::XIEventMask::RAW_MOTION] };
    c.xinput_xi_select_events(root, &[mask]).unwrap().check().unwrap();
    e.x().input(Input::MoveBy(-7, 3));
    let Event::XinputRawMotion(m) = wait(&c, |e| matches!(e, Event::XinputRawMotion(_))) else { unreachable!() };
    assert_eq!((m.axisvalues_raw[0].integral, m.axisvalues_raw[1].integral), (-7, 3));
}

#[test]
fn present_completes_and_releases_the_pixmap() {
    use present::ConnectionExt;
    let e = Env::new("present");
    let c = e.connect();
    let root = c.setup().roots[0].root;
    c.extension_information(present::X11_EXTENSION_NAME).unwrap().unwrap();
    let w = window(&c, root, Rect::new(0, 0, 64, 64), EventMask::NO_EVENT);
    let (p, gc, eid) = (c.generate_id().unwrap(), c.generate_id().unwrap(), c.generate_id().unwrap());
    c.create_pixmap(24, p, w, 64, 64).unwrap().check().unwrap();
    c.create_gc(gc, p, &CreateGCAux::new().foreground(0x0000ff)).unwrap().check().unwrap();
    c.poly_fill_rectangle(p, gc, &[Rectangle { x: 0, y: 0, width: 64, height: 64 }]).unwrap().check().unwrap();
    c.present_select_input(eid, w, present::EventMask::COMPLETE_NOTIFY | present::EventMask::IDLE_NOTIFY).unwrap().check().unwrap();
    c.present_pixmap(w, p, 77, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, &[]).unwrap().check().unwrap();
    let Event::PresentCompleteNotify(n) = wait(&c, |e| matches!(e, Event::PresentCompleteNotify(_))) else { unreachable!() };
    assert_eq!((n.serial, n.window), (77, w));
    let Event::PresentIdleNotify(n) = wait(&c, |e| matches!(e, Event::PresentIdleNotify(_))) else { unreachable!() };
    assert_eq!(n.pixmap, p);
    e.pixel(30, 30, 0x0000ff);
}

#[test]
fn properties_atoms_and_errors() {
    let e = Env::new("prop");
    let c = e.connect();
    let root = c.setup().roots[0].root;
    let w = window(&c, root, Rect::new(5, 6, 70, 80), EventMask::PROPERTY_CHANGE);
    c.change_property8(PropMode::REPLACE, w, AtomEnum::WM_NAME, AtomEnum::STRING, b"Hello").unwrap().check().unwrap();
    c.change_property8(PropMode::APPEND, w, AtomEnum::WM_NAME, AtomEnum::STRING, b" there").unwrap().check().unwrap();
    let p = c.get_property(false, w, AtomEnum::WM_NAME, AtomEnum::ANY, 0, 2).unwrap().reply().unwrap();
    assert_eq!((p.value.as_slice(), p.bytes_after), (&b"Hello th"[..], 3));
    wait(&c, |e| matches!(e, Event::PropertyNotify(_)));
    let found = (0..100).any(|_| {
        std::thread::sleep(Duration::from_millis(10));
        e.x().windows().iter().any(|i| i.title == "Hello there" && i.rect == Rect::new(5, 6, 70, 80))
    });
    assert!(found, "windows: {:?}", e.x().windows());
    let a = c.intern_atom(false, b"MY_ATOM").unwrap().reply().unwrap().atom;
    assert_eq!(c.get_atom_name(a).unwrap().reply().unwrap().name, b"MY_ATOM");
    assert!(c.map_window(0xdead).unwrap().check().is_err());
    assert!(c.get_geometry(w).unwrap().reply().is_ok(), "the connection survives an error");
}

#[test]
fn garbage_from_one_client_does_not_disturb_others() {
    let e = Env::new("fuzz");
    let good = e.connect();
    let root = good.setup().roots[0].root;
    let mut seed: u64 = std::env::var("FUZZ_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(0x1234_5678_9abc_def1);
    let mut rnd = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for round in 0..60 {
        let mut s = e.raw();
        s.set_read_timeout(Some(Duration::from_millis(300))).unwrap();
        s.set_write_timeout(Some(Duration::from_millis(300))).unwrap();
        s.write_all(&[b'l', 0, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0]).unwrap();
        let _ = s.read(&mut [0u8; 4096]);
        // Valid framing, every opcode, random bodies that often name existing resources.
        let mut b = vec![];
        for op in 1..=135u8 {
            let words = (rnd() % 12) as u16;
            b.extend([op, (rnd() % 50) as u8]);
            b.extend((words + 1).to_le_bytes());
            for _ in 0..words {
                let v = match rnd() % 4 {
                    0 => root,
                    1 => 0x200000 * (1 + round % 40) + rnd() as u32 % 8,
                    2 => rnd() as u32 % 300,
                    _ => rnd() as u32,
                };
                b.extend(v.to_le_bytes());
            }
        }
        let _ = s.write_all(&b);
        let _ = s.read(&mut [0u8; 65536]);
    }
    let w = window(&good, root, Rect::new(0, 0, 640, 480), EventMask::NO_EVENT);
    good.configure_window(w, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE)).unwrap().check().unwrap();
    e.pixel(300, 200, 0x102030);
}
