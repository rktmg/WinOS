//! While a Windows app runs: touch-to-mouse translation, on-screen controls and the session bar.
use crate::canvas::*;
use crate::text::Weight::{Regular, Semibold};
use crate::ui::*;
use std::collections::HashMap;
use winos_runtime::core::model::PointerMode;
use winos_runtime::gamepad::{button, Pad};
use winos_runtime::xserver::{keys, Input};

/// Touch phases as delivered by Android, one entry per finger.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    Down,
    Move,
    Up,
}
#[derive(Clone, Copy, Debug)]
pub struct Touch {
    pub finger: i32,
    pub phase: Phase,
    pub x: f32,
    pub y: f32,
    /// Seconds.
    pub t: f32,
}

const TAP_TIME: f32 = 0.25;
const TAP_DIST: f32 = 12.0;
const LONG_PRESS: f32 = 0.5;

struct Finger {
    start: (f32, f32),
    at: (f32, f32),
    t0: f32,
    moved: bool,
}
/// Turns touches on the app's picture into mouse input. Coordinates are in dp.
pub struct Mouse {
    pub mode: PointerMode,
    /// Guest pixels per dp.
    pub speed: f32,
    /// Area showing the guest screen, and the guest size.
    pub view: R,
    pub guest: (i32, i32),
    fingers: HashMap<i32, Finger>,
    most: usize,
    held: bool,
    last_tap: Option<(f32, (f32, f32))>,
    rest: (f32, f32),
    wheel: f32,
}
impl Mouse {
    pub fn new() -> Self {
        Self {
            mode: PointerMode::Trackpad,
            speed: 1.0,
            view: r(0.0, 0.0, 1.0, 1.0),
            guest: (1, 1),
            fingers: HashMap::new(),
            most: 0,
            held: false,
            last_tap: None,
            rest: (0.0, 0.0),
            wheel: 0.0,
        }
    }
    fn to_guest(&self, x: f32, y: f32) -> Input {
        let gx = (x - self.view.x) / self.view.w * self.guest.0 as f32;
        let gy = (y - self.view.y) / self.view.h * self.guest.1 as f32;
        Input::Move((gx as i32).clamp(0, self.guest.0 - 1), (gy as i32).clamp(0, self.guest.1 - 1))
    }
    pub fn touch(&mut self, e: Touch, out: &mut Vec<Input>) {
        let click = |b: u8, out: &mut Vec<Input>| out.extend([Input::Button(b, true), Input::Button(b, false)]);
        match e.phase {
            Phase::Down => {
                self.fingers.insert(e.finger, Finger { start: (e.x, e.y), at: (e.x, e.y), t0: e.t, moved: false });
                self.most = self.most.max(self.fingers.len());
                if self.fingers.len() == 1 {
                    if self.mode == PointerMode::Direct {
                        out.push(self.to_guest(e.x, e.y));
                    }
                    // A tap followed quickly by a press drags with the left button.
                    let again = self.last_tap.take().is_some_and(|(t, p)| e.t - t < 0.3 && (p.0 - e.x).hypot(p.1 - e.y) < 40.0);
                    if again && self.mode == PointerMode::Trackpad {
                        self.held = true;
                        out.push(Input::Button(1, true));
                    }
                }
            }
            Phase::Move => {
                let n = self.fingers.len();
                let Some(f) = self.fingers.get_mut(&e.finger) else { return };
                let (dx, dy) = (e.x - f.at.0, e.y - f.at.1);
                let was = f.moved;
                f.moved |= (e.x - f.start.0).hypot(e.y - f.start.1) > TAP_DIST;
                let (moved, start) = (f.moved, f.start);
                if n == 1 && self.mode == PointerMode::Trackpad {
                    f.at = (e.x, e.y);
                    // Small wobbles during a tap must not move the pointer.
                    if !moved && !self.held {
                        return;
                    }
                    let k = self.speed * self.guest.0 as f32 / self.view.w.max(1.0);
                    let (x, y) = (dx * k + self.rest.0, dy * k + self.rest.1);
                    self.rest = (x.fract(), y.fract());
                    if x.trunc() != 0.0 || y.trunc() != 0.0 {
                        out.push(Input::MoveBy(x as i32, y as i32));
                    }
                } else if n == 1 {
                    f.at = (e.x, e.y);
                    if moved {
                        if !was && !self.held {
                            out.push(self.to_guest(start.0, start.1));
                            out.push(Input::Button(1, true));
                            self.held = true;
                        }
                        out.push(self.to_guest(e.x, e.y));
                    }
                } else if moved {
                    f.at = (e.x, e.y);
                    // Two fingers scroll; both report, so each counts half.
                    self.wheel += dy / 2.0;
                    while self.wheel.abs() >= 18.0 {
                        click(if self.wheel > 0.0 { 4 } else { 5 }, out);
                        self.wheel -= 18.0 * self.wheel.signum();
                    }
                }
            }
            Phase::Up => {
                let Some(f) = self.fingers.remove(&e.finger) else { return };
                if !self.fingers.is_empty() {
                    return;
                }
                let quick = !f.moved && e.t - f.t0 < TAP_TIME;
                if self.held {
                    self.held = false;
                    out.push(Input::Button(1, false));
                    // Tap-tap without movement is a double click: the second click is this one.
                } else if self.most == 1 && !f.moved {
                    if quick {
                        click(1, out);
                        self.last_tap = Some((e.t, (e.x, e.y)));
                    } else if e.t - f.t0 >= LONG_PRESS {
                        click(3, out);
                    }
                } else if self.most == 2 && quick {
                    click(3, out);
                } else if self.most == 3 && quick {
                    click(2, out);
                }
                self.most = 0;
            }
        }
    }
    pub fn cancel(&mut self, out: &mut Vec<Input>) {
        self.fingers.clear();
        self.most = 0;
        if std::mem::take(&mut self.held) {
            out.push(Input::Button(1, false));
        }
    }
}
impl Default for Mouse {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Controls {
    Off,
    /// Appears to Windows as an Xbox-style controller.
    Gamepad,
    /// Presses keyboard keys and mouse buttons.
    Keyboard,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Part {
    Stick(usize),
    Dpad,
    Button(u16),
    Trigger(usize),
    /// Keyboard mode.
    Key(u8),
    MouseButton(u8),
}
struct Spot {
    part: Part,
    label: &'static str,
    at: R,
}
/// On-screen controls. A finger that starts on a control stays with it.
pub struct Pads {
    pub kind: Controls,
    pub pad: Pad,
    owner: HashMap<i32, usize>,
    pos: HashMap<i32, (f32, f32)>,
    keys: Vec<u8>,
    spots: Vec<Spot>,
    size: (f32, f32),
}
impl Pads {
    pub fn new() -> Self {
        Self { kind: Controls::Off, pad: Pad::default(), owner: HashMap::new(), pos: HashMap::new(), keys: vec![], spots: vec![], size: (0.0, 0.0) }
    }
    fn layout(&mut self, w: f32, h: f32) {
        if self.size == (w, h) && !self.spots.is_empty() {
            return;
        }
        self.size = (w, h);
        let k = (h / 380.0).clamp(0.75, 1.3);
        let c = |x: f32, y: f32, d: f32| r(x - d * k / 2.0, y - d * k / 2.0, d * k, d * k);
        let (lx, rx, by) = (90.0 * k, w - 90.0 * k, h - 92.0 * k);
        let o = 40.0 * k;
        self.spots = if self.kind == Controls::Gamepad {
            vec![
                Spot { part: Part::Stick(0), label: "", at: c(lx, by, 130.0) },
                Spot { part: Part::Dpad, label: "", at: c(lx + 118.0 * k, h - 60.0 * k, 96.0) },
                Spot { part: Part::Stick(1), label: "", at: c(rx - 128.0 * k, h - 64.0 * k, 104.0) },
                Spot { part: Part::Button(button::A), label: "A", at: c(rx, by + o, 50.0) },
                Spot { part: Part::Button(button::B), label: "B", at: c(rx + o, by, 50.0) },
                Spot { part: Part::Button(button::X), label: "X", at: c(rx - o, by, 50.0) },
                Spot { part: Part::Button(button::Y), label: "Y", at: c(rx, by - o, 50.0) },
                Spot { part: Part::Trigger(0), label: "L2", at: r(24.0 * k, h * 0.16, 76.0 * k, 38.0 * k) },
                Spot { part: Part::Button(button::L1), label: "L1", at: r(24.0 * k, h * 0.16 + 46.0 * k, 76.0 * k, 38.0 * k) },
                Spot { part: Part::Trigger(1), label: "R2", at: r(w - 100.0 * k, h * 0.16, 76.0 * k, 38.0 * k) },
                Spot { part: Part::Button(button::R1), label: "R1", at: r(w - 100.0 * k, h * 0.16 + 46.0 * k, 76.0 * k, 38.0 * k) },
                Spot { part: Part::Button(button::SELECT), label: "Back", at: r(w / 2.0 - 78.0, h - 44.0, 70.0, 32.0) },
                Spot { part: Part::Button(button::START), label: "Start", at: r(w / 2.0 + 8.0, h - 44.0, 70.0, 32.0) },
            ]
        } else {
            vec![
                Spot { part: Part::Stick(0), label: "", at: c(lx, by, 130.0) },
                Spot { part: Part::Key(65), label: "Space", at: c(rx, by + o, 56.0) },
                Spot { part: Part::MouseButton(1), label: "LMB", at: c(rx + o, by - 6.0, 52.0) },
                Spot { part: Part::MouseButton(3), label: "RMB", at: c(rx - o, by - 6.0, 52.0) },
                Spot { part: Part::Key(26), label: "E", at: c(rx, by - o - 12.0, 48.0) },
                Spot { part: Part::Key(9), label: "Esc", at: r(24.0 * k, h * 0.16, 64.0 * k, 38.0 * k) },
                Spot { part: Part::Key(23), label: "Tab", at: r(24.0 * k, h * 0.16 + 46.0 * k, 64.0 * k, 38.0 * k) },
                Spot { part: Part::Key(50), label: "Shift", at: r(w - 100.0 * k, h * 0.16, 76.0 * k, 38.0 * k) },
                Spot { part: Part::Key(37), label: "Ctrl", at: r(w - 100.0 * k, h * 0.16 + 46.0 * k, 76.0 * k, 38.0 * k) },
                Spot { part: Part::Key(36), label: "Enter", at: r(w / 2.0 - 40.0, h - 44.0, 80.0, 32.0) },
            ]
        };
    }
    pub fn set_kind(&mut self, k: Controls, out: &mut Vec<Input>) {
        self.release(out);
        self.kind = k;
        self.spots.clear();
    }
    pub fn release(&mut self, out: &mut Vec<Input>) {
        self.owner.clear();
        self.pos.clear();
        self.pad = Pad::default();
        out.extend(self.keys.drain(..).map(|k| Input::Key(k, false)));
    }
    /// Returns true when the touch belongs to a control.
    pub fn touch(&mut self, e: Touch, w: f32, h: f32, out: &mut Vec<Input>) -> bool {
        if self.kind == Controls::Off {
            return false;
        }
        self.layout(w, h);
        match e.phase {
            Phase::Down => {
                let Some(i) = self.spots.iter().position(|s| s.at.inset(-6.0).contains(e.x, e.y)) else { return false };
                self.owner.insert(e.finger, i);
                self.pos.insert(e.finger, (e.x, e.y));
                if let Part::MouseButton(b) = self.spots[i].part {
                    out.push(Input::Button(b, true));
                }
            }
            Phase::Move => {
                if !self.owner.contains_key(&e.finger) {
                    return false;
                }
                self.pos.insert(e.finger, (e.x, e.y));
            }
            Phase::Up => {
                let Some(i) = self.owner.remove(&e.finger) else { return false };
                self.pos.remove(&e.finger);
                if let Part::MouseButton(b) = self.spots[i].part {
                    out.push(Input::Button(b, false));
                }
            }
        }
        self.recompute(out);
        true
    }
    fn stick(&self, i: usize) -> (f32, f32) {
        let Some((f, _)) = self.owner.iter().find(|o| *o.1 == i) else { return (0.0, 0.0) };
        let (cx, cy) = self.spots[i].at.center();
        let (x, y) = self.pos[f];
        let rad = self.spots[i].at.w * 0.38;
        let (dx, dy) = ((x - cx) / rad, (y - cy) / rad);
        let len = dx.hypot(dy).max(1.0);
        (dx / len, dy / len)
    }
    fn recompute(&mut self, out: &mut Vec<Input>) {
        let mut p = Pad::default();
        let mut keys = vec![];
        for (i, s) in self.spots.iter().enumerate() {
            let on = self.owner.values().any(|o| *o == i);
            match s.part {
                Part::Stick(n) => {
                    let (x, y) = self.stick(i);
                    (p.axes[n * 2], p.axes[n * 2 + 1]) = (x, y);
                    if self.kind == Controls::Keyboard {
                        // W, S, A, D
                        for (k, v) in [(25, -y), (39, y), (38, -x), (40, x)] {
                            if v > 0.38 {
                                keys.push(k);
                            }
                        }
                    }
                }
                Part::Dpad if on => {
                    let (x, y) = self.stick(i);
                    p.dpad = [y < -0.35, x > 0.35, y > 0.35, x < -0.35];
                }
                Part::Button(b) if on => p.buttons |= b,
                Part::Trigger(n) if on => p.triggers[n] = 1.0,
                Part::Key(k) if on => keys.push(k),
                _ => {}
            }
        }
        if self.kind == Controls::Gamepad {
            self.pad = p;
        }
        out.extend(self.keys.iter().filter(|k| !keys.contains(k)).map(|k| Input::Key(*k, false)));
        out.extend(keys.iter().filter(|k| !self.keys.contains(k)).map(|k| Input::Key(*k, true)));
        self.keys = keys;
    }
    pub fn draw(&mut self, ui: &mut Ui) {
        if self.kind == Controls::Off {
            return;
        }
        let (w, h) = ui.size();
        self.layout(w, h);
        for (i, s) in self.spots.iter().enumerate() {
            let on = self.owner.values().any(|o| *o == i);
            let rad = s.at.h.min(s.at.w) / 2.0;
            ui.fill(s.at, rad, Color(8, 20, 20, if on { 150 } else { 80 }));
            ui.stroke(s.at, rad, Color(255, 255, 255, if on { 230 } else { 120 }));
            let white = Color(255, 255, 255, 220);
            match s.part {
                Part::Stick(_) => {
                    let (x, y) = self.stick(i);
                    let (cx, cy) = s.at.center();
                    let d = s.at.w * 0.44;
                    ui.fill(r(cx + x * s.at.w * 0.28 - d / 2.0, cy + y * s.at.w * 0.28 - d / 2.0, d, d), d / 2.0, Color(255, 255, 255, 120));
                }
                Part::Dpad => {
                    let (cx, cy) = s.at.center();
                    let (l, t) = (s.at.w * 0.7, s.at.w * 0.22);
                    ui.fill(r(cx - l / 2.0, cy - t / 2.0, l, t), 4.0, Color(255, 255, 255, 130));
                    ui.fill(r(cx - t / 2.0, cy - l / 2.0, t, l), 4.0, Color(255, 255, 255, 130));
                }
                _ => ui.label_center(s.label, s.at, if s.label.len() > 2 { 12.0 } else { 16.0 }, Semibold, white),
            }
        }
    }
}
impl Default for Pads {
    fn default() -> Self {
        Self::new()
    }
}

/// Keys that phone keyboards lack.
pub const EXTRA_KEYS: [(&str, u8); 14] = [
    ("Esc", 9),
    ("Tab", 23),
    ("Ctrl", 37),
    ("Alt", 64),
    ("Shift", 50),
    ("Win", 133),
    ("Del", 119),
    ("←", 113),
    ("↑", 111),
    ("↓", 116),
    ("→", 114),
    ("Home", 110),
    ("End", 115),
    ("F4", 70),
];
/// Row of extra keys above the soft keyboard. Modifiers stay pressed until tapped again.
pub fn key_row(ui: &mut Ui, y: f32, sticky: &mut Vec<u8>, out: &mut Vec<Input>) {
    let (w, _) = ui.size();
    let bar = r(0.0, y, w, 46.0);
    ui.fill(bar, 0.0, ui.th.nav);
    let n = EXTRA_KEYS.len() as f32;
    let bw = ((w - 12.0) / n).max(30.0);
    for (i, (name, k)) in EXTRA_KEYS.iter().enumerate() {
        let a = r(6.0 + i as f32 * bw, y + 5.0, bw - 4.0, 36.0);
        let on = sticky.contains(k);
        ui.fill(a, 6.0, if on { ui.th.accent } else { ui.th.card });
        let c = if on { ui.th.on_accent } else { ui.th.text };
        ui.label_center(name, a, T_SMALL, Regular, c);
        if ui.tap(a) {
            if matches!(k, 37 | 64 | 50 | 133) {
                out.push(Input::Key(*k, !on));
                if on {
                    sticky.retain(|s| s != k)
                } else {
                    sticky.push(*k)
                }
            } else {
                out.extend([Input::Key(*k, true), Input::Key(*k, false)]);
                out.extend(sticky.drain(..).map(|s| Input::Key(s, false)));
            }
        }
    }
}
/// Sends text typed on the soft keyboard. With a modifier held, characters become key presses.
pub fn type_text(s: &str, sticky: &mut Vec<u8>, out: &mut Vec<Input>) {
    for c in s.chars() {
        match keys::key_for_char(c.to_ascii_lowercase()).filter(|_| !sticky.is_empty()) {
            Some((k, _)) => out.extend([Input::Key(k, true), Input::Key(k, false)]),
            None => out.push(Input::Char(c)),
        }
    }
    out.extend(sticky.drain(..).map(|s| Input::Key(s, false)));
}

#[cfg(test)]
mod tests {
    use super::*;
    fn mouse(m: PointerMode) -> Mouse {
        let mut x = Mouse::new();
        (x.mode, x.view, x.guest) = (m, r(100.0, 0.0, 640.0, 360.0), (1280, 720));
        x
    }
    fn run(m: &mut Mouse, l: &[(i32, Phase, f32, f32, f32)]) -> Vec<String> {
        let mut out = vec![];
        l.iter().for_each(|&(finger, phase, x, y, t)| m.touch(Touch { finger, phase, x, y, t }, &mut out));
        out.iter().map(|i| format!("{i:?}")).collect()
    }
    use Phase::*;
    #[test]
    fn trackpad_moves_and_clicks() {
        let mut m = mouse(PointerMode::Trackpad);
        assert_eq!(run(&mut m, &[(0, Down, 200.0, 200.0, 0.0), (0, Up, 202.0, 200.0, 0.1)]), ["Button(1, true)", "Button(1, false)"]);
        let v = run(&mut m, &[(0, Down, 300.0, 100.0, 2.0), (0, Move, 320.0, 100.0, 2.1), (0, Up, 320.0, 100.0, 2.2)]);
        assert_eq!(v, ["MoveBy(40, 0)"]);
    }
    #[test]
    fn tap_then_hold_drags() {
        let mut m = mouse(PointerMode::Trackpad);
        let v = run(&mut m, &[(0, Down, 5.0, 5.0, 0.0), (0, Up, 5.0, 5.0, 0.1), (0, Down, 5.0, 5.0, 0.2), (0, Move, 25.0, 5.0, 0.4), (0, Up, 25.0, 5.0, 0.9)]);
        assert_eq!(v, ["Button(1, true)", "Button(1, false)", "Button(1, true)", "MoveBy(40, 0)", "Button(1, false)"]);
    }
    #[test]
    fn two_finger_tap_is_right_click_and_drag_scrolls() {
        let mut m = mouse(PointerMode::Trackpad);
        let v = run(&mut m, &[(0, Down, 5.0, 5.0, 0.0), (1, Down, 50.0, 5.0, 0.02), (0, Up, 5.0, 5.0, 0.1), (1, Up, 50.0, 5.0, 0.12)]);
        assert_eq!(v, ["Button(3, true)", "Button(3, false)"]);
        let v = run(
            &mut m,
            &[
                (0, Down, 5.0, 100.0, 1.0),
                (1, Down, 50.0, 100.0, 1.0),
                (0, Move, 5.0, 140.0, 1.1),
                (1, Move, 50.0, 140.0, 1.1),
                (0, Up, 5.0, 140.0, 1.5),
                (1, Up, 50.0, 140.0, 1.5),
            ],
        );
        assert_eq!(v, ["Button(4, true)", "Button(4, false)", "Button(4, true)", "Button(4, false)"]);
    }
    #[test]
    fn direct_mode_maps_to_the_picture() {
        let mut m = mouse(PointerMode::Direct);
        let v = run(&mut m, &[(0, Down, 420.0, 180.0, 0.0), (0, Up, 420.0, 180.0, 0.1)]);
        assert_eq!(v, ["Move(640, 360)", "Button(1, true)", "Button(1, false)"]);
        let v = run(&mut m, &[(0, Down, 0.0, 0.0, 1.0), (0, Up, 0.0, 0.0, 1.8)]);
        assert_eq!(v, ["Move(0, 0)", "Button(3, true)", "Button(3, false)"]);
    }
    #[test]
    fn stick_presses_and_releases_wasd() {
        let mut p = Pads::new();
        let mut out = vec![];
        p.set_kind(Controls::Keyboard, &mut out);
        p.layout(800.0, 380.0);
        let (cx, cy) = p.spots[0].at.center();
        let t = |phase, x, y| Touch { finger: 3, phase, x, y, t: 0.0 };
        assert!(p.touch(t(Down, cx, cy), 800.0, 380.0, &mut out));
        p.touch(t(Move, cx, cy - 60.0), 800.0, 380.0, &mut out);
        p.touch(t(Up, cx, cy - 60.0), 800.0, 380.0, &mut out);
        assert_eq!(format!("{out:?}"), "[Key(25, true), Key(25, false)]");
        assert!(!p.touch(t(Down, 400.0, 100.0), 800.0, 380.0, &mut out), "free areas belong to the mouse");
    }
    #[test]
    fn modifiers_turn_text_into_shortcuts() {
        let (mut s, mut out) = (vec![37], vec![]);
        type_text("c", &mut s, &mut out);
        assert_eq!(format!("{out:?}"), "[Key(54, true), Key(54, false), Key(37, false)]");
        assert!(s.is_empty());
    }
}
