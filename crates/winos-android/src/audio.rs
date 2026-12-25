//! Sound output through AAudio (Android 8 and newer).
use std::ffi::c_void;
use std::io;
use winos_runtime::audio::{Format, Output, Sample, Stream};

extern "C" {
    fn AAudio_createStreamBuilder(b: *mut *mut c_void) -> i32;
    fn AAudioStreamBuilder_setFormat(b: *mut c_void, f: i32);
    fn AAudioStreamBuilder_setChannelCount(b: *mut c_void, n: i32);
    fn AAudioStreamBuilder_setSampleRate(b: *mut c_void, r: i32);
    fn AAudioStreamBuilder_setBufferCapacityInFrames(b: *mut c_void, n: i32);
    fn AAudioStreamBuilder_openStream(b: *mut c_void, s: *mut *mut c_void) -> i32;
    fn AAudioStreamBuilder_delete(b: *mut c_void) -> i32;
    fn AAudioStream_requestStart(s: *mut c_void) -> i32;
    fn AAudioStream_requestPause(s: *mut c_void) -> i32;
    fn AAudioStream_requestFlush(s: *mut c_void) -> i32;
    fn AAudioStream_requestStop(s: *mut c_void) -> i32;
    fn AAudioStream_close(s: *mut c_void) -> i32;
    fn AAudioStream_write(s: *mut c_void, data: *const c_void, frames: i32, timeout: i64) -> i32;
    fn AAudioStream_setBufferSizeInFrames(s: *mut c_void, n: i32) -> i32;
}
const PCM_I16: i32 = 1;
const PCM_FLOAT: i32 = 2;
const SECOND: i64 = 1_000_000_000;

pub struct AAudio;
struct Player {
    raw: *mut c_void,
    frame: usize,
    playing: bool,
}
// SAFETY: a stream is owned by one audio thread; AAudio allows creation and use on any single thread.
unsafe impl Send for Player {}

fn check(r: i32) -> io::Result<i32> {
    if r < 0 {
        Err(io::Error::other(format!("AAudio error {r}")))
    } else {
        Ok(r)
    }
}
impl Output for AAudio {
    fn open(&self, f: Format) -> io::Result<Box<dyn Stream>> {
        // SAFETY: the builder is created, used and deleted here; the stream is owned by `Player`.
        unsafe {
            let mut b = std::ptr::null_mut();
            check(AAudio_createStreamBuilder(&mut b))?;
            AAudioStreamBuilder_setFormat(b, if f.sample == Sample::F32 { PCM_FLOAT } else { PCM_I16 });
            AAudioStreamBuilder_setChannelCount(b, f.channels as i32);
            AAudioStreamBuilder_setSampleRate(b, f.rate as i32);
            AAudioStreamBuilder_setBufferCapacityInFrames(b, f.buffer as i32 * 2);
            let mut s = std::ptr::null_mut();
            let r = AAudioStreamBuilder_openStream(b, &mut s);
            AAudioStreamBuilder_delete(b);
            check(r)?;
            let p = Player { raw: s, frame: f.channels as usize * if f.sample == Sample::F32 { 4 } else { 2 }, playing: true };
            AAudioStream_setBufferSizeInFrames(s, f.buffer as i32);
            check(AAudioStream_requestStart(s))?;
            Ok(Box::new(p))
        }
    }
}
impl Stream for Player {
    fn write(&mut self, d: &[u8]) -> io::Result<()> {
        if !self.playing {
            self.resume();
        }
        let mut at = 0;
        while d.len() - at >= self.frame {
            let frames = ((d.len() - at) / self.frame) as i32;
            // SAFETY: `frames` whole frames are readable from `at`.
            let n = check(unsafe { AAudioStream_write(self.raw, d[at..].as_ptr().cast(), frames, SECOND) })?;
            if n == 0 {
                return Err(io::ErrorKind::TimedOut.into());
            }
            at += n as usize * self.frame;
        }
        Ok(())
    }
    fn pause(&mut self) {
        self.playing = false;
        // SAFETY: valid stream; a failure only means it was not playing.
        unsafe { AAudioStream_requestPause(self.raw) };
    }
    fn resume(&mut self) {
        self.playing = true;
        // SAFETY: as above.
        unsafe { AAudioStream_requestStart(self.raw) };
    }
    fn flush(&mut self) {
        // AAudio only flushes paused streams.
        if !self.playing {
            // SAFETY: as above.
            unsafe { AAudioStream_requestFlush(self.raw) };
        }
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        // SAFETY: last use of the stream.
        unsafe {
            AAudioStream_requestStop(self.raw);
            AAudioStream_close(self.raw);
        }
    }
}
