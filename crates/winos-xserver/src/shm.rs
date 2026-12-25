//! Shared memory. Android has no System V shared memory, so the guest glibc asks this
//! server for segments over a socket and receives an ashmem descriptor instead.
use crate::sock;
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Largest single segment a guest may request.
const MAX_SEGMENT: usize = 512 << 20;

#[cfg(target_os = "android")]
fn create_fd(size: usize) -> io::Result<OwnedFd> {
    extern "C" {
        fn ASharedMemory_create(name: *const libc::c_char, size: usize) -> libc::c_int;
    }
    // SAFETY: the name is a NUL-terminated literal; the call returns an owned descriptor or a negative value.
    let fd = unsafe { ASharedMemory_create(c"winos-shm".as_ptr(), size) };
    // SAFETY: `fd` was just created and is owned by nobody else.
    if fd < 0 { Err(io::Error::last_os_error()) } else { Ok(unsafe { OwnedFd::from_raw_fd(fd) }) }
}

#[cfg(not(target_os = "android"))]
fn create_fd(size: usize) -> io::Result<OwnedFd> {
    // SAFETY: the name is a NUL-terminated literal; the descriptor is wrapped at once.
    unsafe {
        let fd = libc::memfd_create(c"winos-shm".as_ptr(), libc::MFD_CLOEXEC);
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let fd = OwnedFd::from_raw_fd(fd);
        if libc::ftruncate(fd.as_raw_fd(), size as _) < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(fd)
    }
}

/// A shared mapping of a descriptor.
pub struct Mapping {
    ptr: *mut u8,
    map_len: usize,
    skip: usize,
}
// SAFETY: the mapping is owned; bytes are only reached through raw copies, never through `&[u8]`.
unsafe impl Send for Mapping {}
unsafe impl Sync for Mapping {}

impl Mapping {
    pub fn new(fd: &OwnedFd, len: usize, offset: usize, writable: bool) -> io::Result<Self> {
        if len == 0 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        // SAFETY: sysconf has no preconditions; mmap is checked for failure.
        unsafe {
            let page = libc::sysconf(libc::_SC_PAGESIZE) as usize;
            let skip = offset % page;
            let map_len = len + skip;
            // A guest can pass a descriptor shorter than it claims; touching the hole would raise SIGBUS.
            let mut st: libc::stat = std::mem::zeroed();
            if libc::fstat(fd.as_raw_fd(), &mut st) == 0
                && (st.st_mode & libc::S_IFMT) == libc::S_IFREG
                && (st.st_size as usize) < offset + len
            {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            let prot = libc::PROT_READ | if writable { libc::PROT_WRITE } else { 0 };
            let p = libc::mmap(std::ptr::null_mut(), map_len, prot, libc::MAP_SHARED, fd.as_raw_fd(), (offset - skip) as _);
            if p == libc::MAP_FAILED {
                return Err(io::Error::last_os_error());
            }
            Ok(Self { ptr: p.cast(), map_len, skip })
        }
    }
    pub fn len(&self) -> usize {
        self.map_len - self.skip
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// Copies out of guest memory. Returns false when the range is out of bounds.
    pub fn read(&self, at: usize, out: &mut [u8]) -> bool {
        if at.checked_add(out.len()).is_none_or(|e| e > self.len()) {
            return false;
        }
        // SAFETY: the range was checked; the guest may race on these bytes, which only affects their value.
        unsafe { std::ptr::copy_nonoverlapping(self.ptr.add(self.skip + at), out.as_mut_ptr(), out.len()) };
        true
    }
    pub fn write(&self, at: usize, data: &[u8]) -> bool {
        if at.checked_add(data.len()).is_none_or(|e| e > self.len()) {
            return false;
        }
        // SAFETY: the range was checked and callers map writable before writing.
        unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), self.ptr.add(self.skip + at), data.len()) };
        true
    }
    pub(crate) fn atomic_i32(&self) -> Option<&std::sync::atomic::AtomicI32> {
        // SAFETY: a mapping starts page-aligned; `skip == 0` keeps that and four bytes are present.
        (self.skip == 0 && self.len() >= 4).then(|| unsafe { &*self.ptr.cast() })
    }
}
impl Drop for Mapping {
    fn drop(&mut self) {
        // SAFETY: unmaps exactly what `new` mapped.
        unsafe { libc::munmap(self.ptr.cast(), self.map_len) };
    }
}

struct Segment {
    fd: OwnedFd,
    size: usize,
}

/// Segment table shared by the shm server and the X server's MIT-SHM extension.
#[derive(Default)]
pub struct ShmTable {
    next: Mutex<u32>,
    segments: Mutex<HashMap<u32, Segment>>,
}
impl ShmTable {
    pub fn create(&self, size: usize) -> io::Result<u32> {
        if size == 0 || size > MAX_SEGMENT {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let fd = create_fd(size)?;
        let mut n = self.next.lock().unwrap();
        *n += 1;
        self.segments.lock().unwrap().insert(*n, Segment { fd, size });
        Ok(*n)
    }
    pub fn fd(&self, id: u32) -> Option<OwnedFd> {
        self.segments.lock().unwrap().get(&id).and_then(|s| s.fd.try_clone().ok())
    }
    pub fn map(&self, id: u32) -> Option<Mapping> {
        let t = self.segments.lock().unwrap();
        let s = t.get(&id)?;
        Mapping::new(&s.fd, s.size, 0, false).ok()
    }
    pub fn delete(&self, id: u32) {
        self.segments.lock().unwrap().remove(&id);
    }
}

/// A new shared buffer with its descriptor (used by the audio bridge).
pub fn create_shared(size: usize) -> io::Result<(OwnedFd, Mapping)> {
    let fd = create_fd(size)?;
    let m = Mapping::new(&fd, size, 0, true)?;
    Ok((fd, m))
}

const SHMGET: u8 = 0;
const GET_FD: u8 = 1;
const DELETE: u8 = 2;

fn serve(mut s: UnixStream, table: &ShmTable) -> io::Result<()> {
    let mut req = [0u8; 5];
    loop {
        s.read_exact(&mut req)?;
        let arg = u32::from_le_bytes([req[1], req[2], req[3], req[4]]);
        match req[0] {
            SHMGET => {
                let id = table.create(arg as usize).map_or(-1, |i| i as i32);
                s.write_all(&id.to_le_bytes())?;
            }
            GET_FD => {
                let fd = table.fd(arg);
                sock::send_with_fd(&s, &[0], fd.as_ref().map(|f| f.as_raw_fd()))?;
            }
            DELETE => table.delete(arg),
            _ => return Err(io::ErrorKind::InvalidData.into()),
        }
    }
}

/// Runs the segment server until `stop` is set.
pub fn spawn(path: &Path, table: Arc<ShmTable>, stop: Arc<AtomicBool>) -> io::Result<std::thread::JoinHandle<()>> {
    let l = sock::listen(path)?;
    std::thread::Builder::new().name("winos-shm".into()).spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            if !matches!(sock::poll(&[(l.as_raw_fd(), false)], 250), Ok(r) if r[0].0) {
                continue;
            }
            if let Ok((s, _)) = l.accept() {
                let t = table.clone();
                let _ = s.set_nonblocking(false);
                // Each guest call is one short request, so a thread per connection stays cheap.
                let _ = std::thread::Builder::new().name("winos-shm-c".into()).spawn(move || serve(s, &t));
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn segment_round_trip_over_socket() {
        let dir = std::env::temp_dir().join(format!("winos-shm-{}", std::process::id()));
        let stop = Arc::new(AtomicBool::new(false));
        let table = Arc::new(ShmTable::default());
        let h = spawn(&dir.join("SM0"), table.clone(), stop.clone()).unwrap();
        let mut c = UnixStream::connect(dir.join("SM0")).unwrap();
        c.write_all(&[SHMGET, 0, 16, 0, 0]).unwrap();
        let mut id = [0u8; 4];
        c.read_exact(&mut id).unwrap();
        c.write_all(&[GET_FD, id[0], id[1], id[2], id[3]]).unwrap();
        let mut fds = Default::default();
        sock::recv_with_fds(&c, &mut [0u8; 1], &mut fds).unwrap();
        let guest = Mapping::new(&fds.pop_front().unwrap(), 4096, 0, true).unwrap();
        assert!(guest.write(100, b"hello"));
        let host = table.map(u32::from_le_bytes(id)).unwrap();
        let mut out = [0u8; 5];
        assert!(host.read(100, &mut out));
        assert_eq!(&out, b"hello");
        assert!(!host.read(4094, &mut out), "reads past the end are refused");
        stop.store(true, Ordering::Relaxed);
        h.join().unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn refuses_absurd_sizes() {
        let t = ShmTable::default();
        assert!(t.create(0).is_err());
        assert!(t.create(MAX_SEGMENT + 1).is_err());
    }
}
