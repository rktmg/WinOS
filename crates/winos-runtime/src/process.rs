//! Finding and stopping guest processes. Only processes that run from WinOS's own runtime are touched.
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub struct Proc {
    pub pid: i32,
    /// Windows program name, or the helper's name.
    pub name: String,
    pub memory_kb: u64,
    pub stopped: bool,
}

/// Running processes started from `rootfs`.
pub fn list(rootfs: &Path) -> Vec<Proc> {
    let marker = rootfs.join("usr/local/bin/box64");
    let me = std::process::id() as i32;
    let Ok(rd) = std::fs::read_dir("/proc") else { return vec![] };
    let mut v: Vec<Proc> = rd
        .flatten()
        .filter_map(|e| {
            let pid: i32 = e.file_name().to_str()?.parse().ok()?;
            if pid == me {
                return None;
            }
            let cmd = std::fs::read(e.path().join("cmdline")).ok()?;
            let args: Vec<&[u8]> = cmd.split(|&b| b == 0).filter(|a| !a.is_empty()).collect();
            let exe = std::fs::read_link(e.path().join("exe")).ok();
            // Wine rewrites its command line, so the executable link is the reliable test.
            let ours = exe.as_deref() == Some(&marker) || args.iter().take(4).any(|a| *a == marker.as_os_str().as_bytes());
            if !ours {
                return None;
            }
            let text = |a: &&[u8]| String::from_utf8_lossy(a).into_owned();
            let name = args
                .iter()
                .map(text)
                .find(|a| a.to_lowercase().ends_with(".exe"))
                .or_else(|| args.iter().map(text).find(|a| a.contains("wineserver")))
                .map(|a| a.rsplit(['/', '\\']).next().unwrap_or("").to_string())
                .unwrap_or_else(|| "wine".into());
            let status = std::fs::read_to_string(e.path().join("status")).unwrap_or_default();
            let get = |k: &str| status.lines().find_map(|l| l.strip_prefix(k)).map(str::trim).unwrap_or("").to_string();
            Some(Proc { pid, name, memory_kb: get("VmRSS:").split_whitespace().next().and_then(|v| v.parse().ok()).unwrap_or(0), stopped: get("State:").starts_with('T') })
        })
        .collect();
    v.sort_by_key(|p| p.pid);
    v
}
fn signal(pid: i32, sig: i32) {
    if pid > 1 {
        // SAFETY: plain signal to a pid that was just verified to belong to the runtime.
        unsafe { libc::kill(pid, sig) };
    }
}
/// Ends one process, after checking again that it is ours.
pub fn kill(rootfs: &Path, pid: i32) -> bool {
    let found = list(rootfs).iter().any(|p| p.pid == pid);
    if found {
        signal(pid, libc::SIGKILL);
    }
    found
}
pub fn suspend_all(rootfs: &Path, stop: bool) {
    list(rootfs).iter().for_each(|p| signal(p.pid, if stop { libc::SIGSTOP } else { libc::SIGCONT }));
}
/// Waits up to `grace` for the guest to finish on its own, then ends what is left.
pub fn finish(rootfs: &Path, grace: Duration) {
    let end = Instant::now() + grace;
    while !list(rootfs).is_empty() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(100));
    }
    for _ in 0..20 {
        let left = list(rootfs);
        if left.is_empty() {
            return;
        }
        left.iter().for_each(|p| signal(p.pid, libc::SIGKILL));
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Child, Command};

    /// A fake rootfs whose `usr/local/bin/box64` is a real, long-running executable,
    /// so `list()` recognises it the same way it recognises the real Box64 binary.
    struct Fake {
        dir: std::path::PathBuf,
        child: Child,
    }
    impl Fake {
        fn spawn(name: &str) -> Self {
            // The PID alone can collide with an orphan left by an earlier, forcibly-killed
            // test run in a container with a small PID space, so add a time-based suffix too.
            static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
            let dir = std::env::temp_dir().join(format!("winos-proc-{name}-{}-{now}-{seq}", std::process::id()));
            let bin = dir.join("usr/local/bin");
            std::fs::create_dir_all(&bin).unwrap();
            let marker = bin.join("box64");
            // A marker left running by an earlier, unrelated test keeps the file busy to write;
            // clear it out first so this test does not depend on what ran before it.
            let mut tries = 0;
            loop {
                let _ = std::fs::remove_file(&marker);
                match std::fs::copy("/bin/sleep", &marker) {
                    Ok(_) => break,
                    Err(e) if e.raw_os_error() == Some(libc::ETXTBSY) && tries < 50 => {
                        tries += 1;
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    Err(e) => panic!("could not prepare the fake runtime binary: {e}"),
                }
            }
            // Linux can briefly report a just-copied file as busy to exec even after the
            // copy returned and its handle was closed; retry the spawn itself too.
            let mut tries = 0;
            let child = loop {
                match Command::new(&marker).arg("30").spawn() {
                    Ok(c) => break c,
                    Err(e) if e.raw_os_error() == Some(libc::ETXTBSY) && tries < 50 => {
                        tries += 1;
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    Err(e) => panic!("could not start the fake runtime binary: {e}"),
                }
            };
            // Wait for it to be visible under /proc before the test relies on it.
            for _ in 0..200 {
                if !list(&dir).is_empty() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Self { dir, child }
        }
    }
    impl Drop for Fake {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// Minimizing (Pause) only has to freeze the guest, never end it: `Session::suspend`
    /// calls exactly this, and `Child::try_wait` must keep reporting "still running" so the
    /// watch loop does not treat a suspended program as one that has exited.
    #[test]
    fn suspending_a_process_does_not_end_it() {
        let mut f = Fake::spawn("suspend");
        assert_eq!(f.child.try_wait().unwrap(), None, "should be running before suspending");
        suspend_all(&f.dir, true);
        // Give the kernel a moment to apply SIGSTOP before checking its state.
        let mut stopped = false;
        for _ in 0..200 {
            if list(&f.dir).iter().any(|p| p.pid == f.child.id() as i32 && p.stopped) {
                stopped = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(stopped, "the process should be marked stopped after SIGSTOP");
        // A stopped (not exited) child must never be reported as having ended.
        assert_eq!(f.child.try_wait().unwrap(), None, "a minimized app must not look like it ended");
        suspend_all(&f.dir, false);
        let mut running = false;
        for _ in 0..200 {
            if list(&f.dir).iter().any(|p| p.pid == f.child.id() as i32 && !p.stopped) {
                running = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(running, "the process should be running again after SIGCONT");
        assert_eq!(f.child.try_wait().unwrap(), None, "restoring must not end it either");
    }

    /// Rapidly minimizing and restoring (a quick double home-button press, or the system
    /// pausing and resuming an Activity in quick succession) must leave the process alive.
    #[test]
    fn repeated_minimize_and_restore_cycles_leave_the_process_running() {
        let mut f = Fake::spawn("cycle");
        for _ in 0..20 {
            suspend_all(&f.dir, true);
            suspend_all(&f.dir, false);
        }
        assert_eq!(f.child.try_wait().unwrap(), None, "cycling suspend/resume must not end the process");
        assert!(!list(&f.dir).is_empty(), "the process must still be ours to find after cycling");
    }

    /// `close()` resumes with SIGCONT before asking the guest to end, so a program that was
    /// minimized when the user chose to close it is not left frozen and unkillable.
    #[test]
    fn a_suspended_process_can_still_be_ended() {
        let mut f = Fake::spawn("close");
        suspend_all(&f.dir, true);
        let mut stopped = false;
        for _ in 0..200 {
            if list(&f.dir).iter().all(|p| p.stopped) && !list(&f.dir).is_empty() {
                stopped = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(stopped, "the process should be stopped before we try to end it");
        suspend_all(&f.dir, false);
        finish(&f.dir, Duration::from_millis(200));
        for _ in 0..200 {
            if list(&f.dir).is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(list(&f.dir).is_empty(), "finish() must be able to end a process that had been suspended");
        let _ = f.child.wait();
    }
}
