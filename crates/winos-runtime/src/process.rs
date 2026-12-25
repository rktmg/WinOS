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
            Some(Proc {
                pid,
                name,
                memory_kb: get("VmRSS:").split_whitespace().next().and_then(|v| v.parse().ok()).unwrap_or(0),
                stopped: get("State:").starts_with('T'),
            })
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
