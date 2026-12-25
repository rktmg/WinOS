//! Game controllers. The bundled Wine asks for them over a local UDP port and receives state updates.
use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const PORT: u16 = 7947;
const GET_GAMEPAD: u8 = 8;
const STATE: u8 = 9;
const RELEASE: u8 = 10;
const RUMBLE: u8 = 19;
pub const SLOTS: usize = 4;

/// Button bits in the order the guest expects.
pub mod button {
    pub const A: u16 = 1;
    pub const B: u16 = 1 << 1;
    pub const X: u16 = 1 << 2;
    pub const Y: u16 = 1 << 3;
    pub const L1: u16 = 1 << 4;
    pub const R1: u16 = 1 << 5;
    pub const SELECT: u16 = 1 << 6;
    pub const START: u16 = 1 << 7;
    pub const L3: u16 = 1 << 8;
    pub const R3: u16 = 1 << 9;
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pad {
    pub buttons: u16,
    /// Up, right, down, left.
    pub dpad: [bool; 4],
    /// Left x/y, right x/y in -1..1.
    pub axes: [f32; 4],
    pub triggers: [f32; 2],
}
impl Pad {
    /// Hat direction clockwise from up, or -1.
    fn hat(&self) -> i8 {
        match self.dpad {
            [true, true, ..] => 1,
            [_, true, true, _] => 3,
            [_, _, true, true] => 5,
            [true, _, _, true] => 7,
            [true, ..] => 0,
            [_, true, ..] => 2,
            [_, _, true, _] => 4,
            [.., true] => 6,
            _ => -1,
        }
    }
    fn encode(&self, slot: u8) -> [u8; 256] {
        let mut b = [0u8; 256];
        b[0] = STATE;
        b[1] = slot;
        b[2..4].copy_from_slice(&self.buttons.to_le_bytes());
        b[4] = self.hat() as u8;
        for (i, v) in self.axes.iter().chain(&self.triggers).enumerate() {
            let v = (v.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
            b[5 + i * 2..7 + i * 2].copy_from_slice(&v.to_le_bytes());
        }
        b
    }
}

#[derive(Default)]
struct Inner {
    names: [Option<String>; SLOTS],
    pads: [Pad; SLOTS],
    clients: Vec<SocketAddr>,
    /// `(slot, strong, weak, milliseconds)`
    rumble: Vec<(usize, u32, u32, u32)>,
}
pub struct Gamepads {
    sock: UdpSocket,
    inner: Arc<Mutex<Inner>>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

fn describe(names: &[Option<String>; SLOTS]) -> [u8; 256] {
    let mut b = [0u8; 256];
    b[0] = GET_GAMEPAD;
    for (i, n) in names.iter().enumerate() {
        let Some(n) = n else { continue };
        let o = 1 + i * 60;
        // Connected, ten buttons, X-Y-RX-RY-Z-RZ axes, rumble supported.
        b[o..o + 4].copy_from_slice(&[1, 10, 1, 1]);
        b[o + 4..o + 6].copy_from_slice(&0x045eu16.to_le_bytes());
        b[o + 6..o + 8].copy_from_slice(&0x028eu16.to_le_bytes());
        let mut end = n.len().min(48);
        while !n.is_char_boundary(end) {
            end -= 1;
        }
        b[o + 8] = end as u8;
        b[o + 9..o + 9 + end].copy_from_slice(&n.as_bytes()[..end]);
    }
    b
}

impl Gamepads {
    pub fn start() -> io::Result<Self> {
        Self::bind(PORT)
    }
    fn bind(port: u16) -> io::Result<Self> {
        let sock = UdpSocket::bind(("127.0.0.1", port))?;
        sock.set_read_timeout(Some(Duration::from_millis(250)))?;
        let inner: Arc<Mutex<Inner>> = Arc::default();
        let stop = Arc::new(AtomicBool::new(false));
        let (rx, i, st) = (sock.try_clone()?, inner.clone(), stop.clone());
        let thread = std::thread::Builder::new().name("winos-gamepad".into()).spawn(move || {
            let mut b = [0u8; 256];
            while !st.load(Ordering::Relaxed) {
                let Ok((n, from)) = rx.recv_from(&mut b) else { continue };
                let mut g = i.lock().unwrap();
                match b[0] {
                    GET_GAMEPAD if n >= 1 => {
                        if g.names.iter().any(|n| n.is_some()) && !g.clients.contains(&from) {
                            g.clients.push(from);
                        }
                        let _ = rx.send_to(&describe(&g.names), from);
                    }
                    RELEASE => g.clients.retain(|c| *c != from),
                    RUMBLE if n >= 14 && (b[1] as usize) < SLOTS => {
                        let v = |at: usize| u32::from_le_bytes(b[at..at + 4].try_into().unwrap());
                        g.rumble.push((b[1] as usize, v(2), v(6), v(10)));
                    }
                    _ => {}
                }
            }
        })?;
        Ok(Self { sock, inner, stop, thread: Some(thread) })
    }
    pub fn connect(&self, slot: usize, name: Option<String>) {
        if let Some(s) = self.inner.lock().unwrap().names.get_mut(slot) {
            *s = name;
        }
    }
    pub fn update(&self, slot: usize, pad: Pad) {
        let mut g = self.inner.lock().unwrap();
        if slot >= SLOTS || g.pads[slot] == pad {
            return;
        }
        g.pads[slot] = pad;
        let b = pad.encode(slot as u8);
        g.clients.iter().for_each(|c| {
            let _ = self.sock.send_to(&b, c);
        });
    }
    pub fn take_rumble(&self) -> Vec<(usize, u32, u32, u32)> {
        std::mem::take(&mut self.inner.lock().unwrap().rumble)
    }
}
impl Drop for Gamepads {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guest_discovers_pad_and_receives_state() {
        let g = Gamepads::bind(0).unwrap();
        let to = g.sock.local_addr().unwrap();
        g.connect(0, Some("Test pad".into()));
        let c = UdpSocket::bind("127.0.0.1:0").unwrap();
        c.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        c.send_to(&[GET_GAMEPAD], to).unwrap();
        let mut b = [0u8; 256];
        c.recv(&mut b).unwrap();
        assert_eq!((b[1], b[2], &b[10..18]), (1, 10, &b"Test pad"[..]));
        assert_eq!(b[61], 0, "second slot is empty");
        g.update(0, Pad { buttons: button::A | button::START, dpad: [true, true, false, false], axes: [1.0, -1.0, 0.0, 0.0], triggers: [0.0, 1.0] });
        c.recv(&mut b).unwrap();
        assert_eq!((b[0], b[2], b[4]), (STATE, 0x81, 1));
        assert_eq!(i16::from_le_bytes([b[5], b[6]]), 32767);
        assert_eq!(i16::from_le_bytes([b[15], b[16]]), 32767);
    }
}
