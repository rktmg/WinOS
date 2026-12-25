//! Bridge between the guest's ALSA plug-in and an audio output on the host.
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use winos_xserver::{shm, sock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sample {
    I16,
    F32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    pub rate: u32,
    pub channels: u32,
    pub sample: Sample,
    /// Frames the stream should buffer.
    pub buffer: u32,
}
/// One playing stream. `write` blocks until the data is queued.
pub trait Stream: Send {
    fn write(&mut self, data: &[u8]) -> io::Result<()>;
    fn pause(&mut self);
    fn resume(&mut self);
    fn flush(&mut self);
}
pub trait Output: Send + Sync {
    fn open(&self, f: Format) -> io::Result<Box<dyn Stream>>;
}

/// Counters for the Runtime and Diagnostics pages.
#[derive(Default)]
pub struct AudioStats {
    pub streams: AtomicU64,
    pub bytes: AtomicU64,
    pub failures: AtomicU64,
}

const CLOSE: u8 = 0;
const START: u8 = 1;
const STOP: u8 = 2;
const PAUSE: u8 = 3;
const PREPARE: u8 = 4;
const WRITE: u8 = 5;
const DRAIN: u8 = 6;
const POINTER: u8 = 7;
const MIN_BUFFER: u8 = 8;
/// The guest reads the play position from the first four bytes of the shared buffer.
const HEAD: usize = 4;
const MAX_BUFFER: usize = 16 << 20;

/// Guest sample types: U8, S16LE, S16BE, FLOATLE, FLOATBE.
fn width(t: u8) -> Option<usize> {
    [1, 2, 2, 4, 4].get(t as usize).copied()
}
/// Converts guest samples to little-endian I16 or F32.
fn convert(t: u8, data: &mut Vec<u8>) {
    match t {
        0 => *data = data.iter().flat_map(|&b| (((b as i16) - 128) << 8).to_le_bytes()).collect(),
        2 => data.chunks_exact_mut(2).for_each(|c| c.reverse()),
        4 => data.chunks_exact_mut(4).for_each(|c| c.reverse()),
        _ => {}
    }
}
fn latency_frames(rate: u32, ms: u32) -> u32 {
    (rate as u64 * ms as u64 / 1000).max(256).next_multiple_of(256) as u32
}

fn serve(mut s: UnixStream, out: &dyn Output, latency_ms: u32, stats: &AudioStats) -> io::Result<()> {
    let mut stream: Option<Box<dyn Stream>> = None;
    let mut shared: Option<shm::Mapping> = None;
    let (mut ty, mut frame, mut played, mut cap) = (1u8, 4usize, 0u64, 0usize);
    let mut head = [0u8; 5];
    loop {
        s.read_exact(&mut head)?;
        let len = u32::from_le_bytes(head[1..5].try_into().unwrap()) as usize;
        if len > MAX_BUFFER {
            return Err(io::ErrorKind::InvalidData.into());
        }
        match head[0] {
            CLOSE => return Ok(()),
            START => {
                if let Some(x) = &mut stream {
                    x.resume()
                }
            }
            STOP | DRAIN => {
                if let Some(x) = &mut stream {
                    if head[0] == STOP {
                        x.pause();
                    }
                    x.flush();
                }
            }
            PAUSE => {
                if let Some(x) = &mut stream {
                    x.pause()
                }
            }
            PREPARE => {
                let mut b = [0u8; 10];
                s.read_exact(&mut b)?;
                let channels = b[0].clamp(1, 8) as usize;
                let rate = u32::from_le_bytes(b[2..6].try_into().unwrap()).clamp(4000, 192_000);
                let frames = u32::from_le_bytes(b[6..10].try_into().unwrap());
                let Some(w) = width(b[1]) else { return Err(io::ErrorKind::InvalidData.into()) };
                (ty, frame, played) = (b[1], channels * w, 0);
                cap = frames as usize * frame;
                if cap == 0 || cap > MAX_BUFFER {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                let sample = if w == 4 { Sample::F32 } else { Sample::I16 };
                stream = None;
                match out.open(Format { rate, channels: channels as u32, sample, buffer: latency_frames(rate, latency_ms).max(frames) }) {
                    Ok(x) => {
                        stats.streams.fetch_add(1, Ordering::Relaxed);
                        stream = Some(x);
                    }
                    Err(e) => {
                        stats.failures.fetch_add(1, Ordering::Relaxed);
                        eprintln!("audio: could not open an output stream: {e}");
                    }
                }
                let (fd, map) = shm::create_shared(cap + HEAD)?;
                sock::send_with_fd(&s, &[0], Some(fd.as_raw_fd()))?;
                shared = Some(map);
            }
            WRITE => {
                if len > cap {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                let mut data = vec![0; len];
                match &shared {
                    Some(m) => {
                        m.read(HEAD, &mut data);
                        s.write_all(&[1])?;
                    }
                    None => s.read_exact(&mut data)?,
                }
                convert(ty, &mut data);
                if let Some(x) = &mut stream {
                    if x.write(&data).is_err() {
                        // The device went away (headset unplugged): the guest prepares a new stream later.
                        stats.failures.fetch_add(1, Ordering::Relaxed);
                        stream = None;
                    }
                }
                stats.bytes.fetch_add(len as u64, Ordering::Relaxed);
                played += (len / frame) as u64;
                if let Some(m) = &shared {
                    m.write(0, &(played as u32).to_le_bytes());
                }
            }
            POINTER => s.write_all(&(played as u32).to_le_bytes())?,
            MIN_BUFFER => {
                let mut b = [0u8; 6];
                s.read_exact(&mut b)?;
                let w = width(b[1]).unwrap_or(2) * b[0].clamp(1, 8) as usize;
                let rate = u32::from_le_bytes(b[2..6].try_into().unwrap()).clamp(4000, 192_000);
                s.write_all(&((latency_frames(rate, latency_ms) as usize * w) as u32).to_le_bytes())?;
            }
            _ => return Err(io::ErrorKind::InvalidData.into()),
        }
    }
}

pub fn spawn(path: &Path, out: Arc<dyn Output>, latency_ms: u32, stats: Arc<AudioStats>, stop: Arc<AtomicBool>) -> io::Result<std::thread::JoinHandle<()>> {
    let l = sock::listen(path)?;
    std::thread::Builder::new().name("winos-audio".into()).spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            if !matches!(sock::poll(&[(l.as_raw_fd(), false)], 250), Ok(r) if r[0].0) {
                continue;
            }
            if let Ok((s, _)) = l.accept() {
                let _ = s.set_nonblocking(false);
                let (o, st) = (out.clone(), stats.clone());
                let _ = std::thread::Builder::new().name("winos-audio-c".into()).spawn(move || serve(s, &*o, latency_ms, &st));
            }
        }
    })
}

/// Discards sound at real-time speed; used where no device output exists.
pub struct NullOutput;
struct NullStream {
    rate: u64,
}
impl Output for NullOutput {
    fn open(&self, f: Format) -> io::Result<Box<dyn Stream>> {
        let w = if f.sample == Sample::F32 { 4 } else { 2 };
        Ok(Box::new(NullStream { rate: (f.rate * f.channels * w) as u64 }))
    }
}
impl Stream for NullStream {
    fn write(&mut self, d: &[u8]) -> io::Result<()> {
        std::thread::sleep(std::time::Duration::from_micros(d.len() as u64 * 1_000_000 / self.rate));
        Ok(())
    }
    fn pause(&mut self) {}
    fn resume(&mut self) {}
    fn flush(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    #[derive(Default)]
    struct Rec(Arc<Mutex<Vec<u8>>>);
    impl Output for Rec {
        fn open(&self, f: Format) -> io::Result<Box<dyn Stream>> {
            assert_eq!((f.rate, f.channels, f.sample), (22050, 1, Sample::I16));
            Ok(Box::new(Rec(self.0.clone())))
        }
    }
    impl Stream for Rec {
        fn write(&mut self, d: &[u8]) -> io::Result<()> {
            self.0.lock().unwrap().extend(d);
            Ok(())
        }
        fn pause(&mut self) {}
        fn resume(&mut self) {}
        fn flush(&mut self) {}
    }
    #[test]
    fn guest_protocol_plays_converted_samples() {
        let (mut c, s) = UnixStream::pair().unwrap();
        let rec = Rec::default();
        let got = rec.0.clone();
        let h = std::thread::spawn(move || serve(s, &rec, 50, &AudioStats::default()));
        // Prepare: mono, U8, 22050 Hz, 512 frames.
        c.write_all(&[PREPARE, 10, 0, 0, 0, 1, 0]).unwrap();
        c.write_all(&22050u32.to_le_bytes()).unwrap();
        c.write_all(&512u32.to_le_bytes()).unwrap();
        let mut fds = Default::default();
        sock::recv_with_fds(&c, &mut [0u8; 1], &mut fds).unwrap();
        let m = shm::Mapping::new(&fds.pop_front().unwrap(), 516, 0, true).unwrap();
        m.write(HEAD, &[128, 255, 0]);
        c.write_all(&[WRITE, 3, 0, 0, 0]).unwrap();
        c.read_exact(&mut [0u8; 1]).unwrap();
        c.write_all(&[POINTER, 0, 0, 0, 0]).unwrap();
        let mut p = [0u8; 4];
        c.read_exact(&mut p).unwrap();
        assert_eq!(u32::from_le_bytes(p), 3);
        c.write_all(&[CLOSE, 0, 0, 0, 0]).unwrap();
        h.join().unwrap().unwrap();
        let v: Vec<i16> = got.lock().unwrap().chunks(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
        assert_eq!(v, [0, 127 << 8, -128 << 8]);
    }
}
