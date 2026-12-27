//! Every location WinOS uses, derived from the app's private files directory.
use std::path::{Path, PathBuf};

/// Android package id. Runtime binaries have this path compiled in, so its length is fixed:
/// it must equal the 12 characters of the id the binaries were built with.
pub const PACKAGE: &str = "com.winosapp";
pub const UPSTREAM_PACKAGE: &str = "com.winlator";
const _: () = assert!(PACKAGE.len() == UPSTREAM_PACKAGE.len());

#[derive(Clone, Debug)]
pub struct Paths {
    pub files: PathBuf,
}
impl Paths {
    pub fn new(files: impl Into<PathBuf>) -> Self {
        Self { files: files.into() }
    }
    pub fn rootfs(&self) -> PathBuf {
        self.files.join("rootfs")
    }
    pub fn rootfs_marker(&self) -> PathBuf {
        self.files.join("rootfs/.winos-version")
    }
    pub fn tmp(&self) -> PathBuf {
        self.rootfs().join("tmp")
    }
    pub fn envs(&self) -> PathBuf {
        self.files.join("envs")
    }
    pub fn env(&self, id: &str) -> PathBuf {
        self.envs().join(id)
    }
    pub fn prefix(&self, id: &str) -> PathBuf {
        self.env(id).join("prefix")
    }
    /// Files brought in from Android; shown to Windows apps as drive D:.
    pub fn shared(&self) -> PathBuf {
        self.files.join("shared")
    }
    pub fn icons(&self) -> PathBuf {
        self.files.join("icons")
    }
    pub fn logs(&self) -> PathBuf {
        self.files.join("logs")
    }
    pub fn components(&self) -> PathBuf {
        self.files.join("components")
    }
    pub fn backups(&self) -> PathBuf {
        self.files.join("backups")
    }
    pub fn state(&self) -> PathBuf {
        self.files.join("winos.json")
    }
    pub fn x_socket(&self) -> PathBuf {
        self.tmp().join(".X11-unix/X0")
    }
    pub fn shm_socket(&self) -> PathBuf {
        self.tmp().join(".sysvshm/SM0")
    }
    pub fn vulkan_socket(&self) -> PathBuf {
        self.tmp().join(".winosvk/V0")
    }
    pub fn audio_socket(&self) -> PathBuf {
        self.tmp().join(".sound/AS0")
    }
}

/// Reduces an untrusted display name to a safe single file name.
pub fn safe_file_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let s: String = base.chars().map(|c| if c.is_control() || "<>:\"|?*".contains(c) { '_' } else { c }).take(120).collect();
    let s = s.trim().trim_matches('.').trim();
    if s.is_empty() {
        "file".into()
    } else {
        s.into()
    }
}

/// Joins `rel` below `base`, refusing absolute paths and `..`.
pub fn join_inside(base: &Path, rel: &Path) -> Option<PathBuf> {
    use std::path::Component::*;
    let mut out = base.to_path_buf();
    for c in rel.components() {
        match c {
            Normal(p) => out.push(p),
            CurDir => {}
            _ => return None,
        }
    }
    Some(out)
}

/// Resolves symlinks in both and checks that `p` stays below `base`.
pub fn is_inside(base: &Path, p: &Path) -> bool {
    match (base.canonicalize(), p.canonicalize()) {
        (Ok(b), Ok(p)) => p != b && p.starts_with(b),
        _ => false,
    }
}

pub fn dir_size(p: &Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(p) else { return 0 };
    rd.flatten()
        .map(|e| match e.metadata() {
            // `DirEntry::metadata` does not follow links, so linked trees are not counted twice.
            Ok(m) if m.is_dir() => dir_size(&e.path()),
            Ok(m) if m.is_file() => m.len(),
            _ => 0,
        })
        .sum()
}

/// `(free, total)` bytes of the filesystem holding `p`.
pub fn disk_space(p: &Path) -> Option<(u64, u64)> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(p.as_os_str().as_bytes()).ok()?;
    // SAFETY: `c` is NUL-terminated and `s` is a writable statvfs.
    unsafe {
        let mut s: libc::statvfs = std::mem::zeroed();
        (libc::statvfs(c.as_ptr(), &mut s) == 0).then(|| (s.f_bavail as u64 * s.f_frsize as u64, s.f_blocks as u64 * s.f_frsize as u64))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_from_other_apps_are_made_safe() {
        assert_eq!(safe_file_name("../../etc/passwd"), "passwd");
        assert_eq!(safe_file_name("C:\\x\\Setup v1.exe"), "Setup v1.exe");
        assert_eq!(safe_file_name("a:b?.exe"), "a_b_.exe");
        assert_eq!(safe_file_name("..."), "file");
    }
    #[test]
    fn join_refuses_escape() {
        let b = Path::new("/base");
        assert_eq!(join_inside(b, Path::new("a/./b")).unwrap(), Path::new("/base/a/b"));
        assert!(join_inside(b, Path::new("../x")).is_none());
        assert!(join_inside(b, Path::new("/x")).is_none());
    }
}
