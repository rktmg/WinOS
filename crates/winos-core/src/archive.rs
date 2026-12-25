//! Runtime archives (`.tzst`) and environment backups (`.tar.gz`).
use crate::paths::{join_inside, PACKAGE, UPSTREAM_PACKAGE};
use crate::{invalid, Error, IoContext, Result};
use std::io::{self, Read, Write};
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// Largest file accepted from an archive.
const MAX_FILE: u64 = 1 << 30;

/// Counts bytes read, for progress, and stops when cancelled.
struct Meter<'a, R> {
    r: R,
    done: u64,
    report: &'a mut dyn FnMut(u64),
    cancel: &'a AtomicBool,
}
impl<R: Read> Read for Meter<'_, R> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, Cancel));
        }
        let n = self.r.read(b)?;
        self.done += n as u64;
        (self.report)(self.done);
        Ok(n)
    }
}
#[derive(Debug)]
struct Cancel;
impl std::fmt::Display for Cancel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("cancelled")
    }
}
impl std::error::Error for Cancel {}

/// Replaces the package id compiled into runtime files. Both ids have equal length, so
/// offsets inside binaries do not move.
pub fn relocate(data: &mut [u8]) -> usize {
    let at: Vec<usize> = memchr::memmem::find_iter(data, UPSTREAM_PACKAGE.as_bytes()).collect();
    for &i in &at {
        data[i..i + PACKAGE.len()].copy_from_slice(PACKAGE.as_bytes());
    }
    at.len()
}

/// Whether a link at `at` (relative to the root) stays inside the root.
fn link_stays_inside(at: &Path, target: &Path) -> bool {
    let mut depth = at.components().filter(|c| matches!(c, Component::Normal(_))).count() as i32 - 1;
    for c in target.components() {
        match c {
            Component::Normal(_) => depth += 1,
            Component::ParentDir => depth -= 1,
            Component::CurDir => {}
            _ => return false,
        }
        if depth < 0 {
            return false;
        }
    }
    true
}

#[derive(Default)]
pub struct Options<'a> {
    /// Rewrite the upstream package id (runtime archives only).
    pub relocate: bool,
    /// Returns false to skip an entry.
    pub filter: Option<&'a dyn Fn(&Path) -> bool>,
}

fn unpack<R: Read>(tar: R, dest: &Path, opt: &Options, cancel: &AtomicBool) -> Result<Vec<PathBuf>> {
    let mut ar = tar::Archive::new(tar);
    let mut files = vec![];
    let root = {
        std::fs::create_dir_all(dest).ctx("Could not create a folder")?;
        dest.canonicalize().ctx("Could not open the destination")?
    };
    let bad = |e: io::Error| {
        if cancel.load(Ordering::Relaxed) {
            Error::Cancelled
        } else {
            Error::Io("The archive is damaged".into(), e)
        }
    };
    for e in ar.entries().map_err(bad)? {
        let mut e = e.map_err(bad)?;
        let rel = e.path().map_err(bad)?.into_owned();
        let Some(to) = join_inside(&root, &rel) else { return invalid(format!("Unsafe path in archive: {}", rel.display())) };
        if to == root || opt.filter.is_some_and(|f| !f(&rel)) {
            continue;
        }
        let kind = e.header().entry_type();
        // A link created earlier in the archive must not redirect later entries out of the root.
        let parent = to.parent().unwrap_or(&root);
        std::fs::create_dir_all(parent).ctx("Could not create a folder")?;
        if !parent.canonicalize().ctx("Could not open a folder")?.starts_with(&root) {
            return invalid(format!("Unsafe path in archive: {}", rel.display()));
        }
        if kind.is_dir() {
            std::fs::create_dir_all(&to).ctx("Could not create a folder")?;
        } else if kind.is_symlink() {
            let Some(target) = e.link_name().map_err(bad)?.map(|t| t.into_owned()) else { continue };
            // Drive links are created by WinOS itself, never taken from an archive.
            if !link_stays_inside(&rel, &target) {
                continue;
            }
            let _ = std::fs::remove_file(&to);
            symlink(&target, &to).ctx("Could not create a link")?;
        } else if kind.is_file() {
            if e.size() > MAX_FILE {
                return invalid("The archive contains a file that is too large");
            }
            if to.symlink_metadata().is_ok_and(|m| !m.is_dir()) {
                std::fs::remove_file(&to).ctx("Could not replace a file")?;
            }
            let mode = e.header().mode().unwrap_or(0o644);
            let mut f = std::fs::File::create(&to).ctx("Could not write a file")?;
            if opt.relocate {
                let mut data = Vec::with_capacity(e.size() as usize);
                e.read_to_end(&mut data).map_err(bad)?;
                relocate(&mut data);
                f.write_all(&data).ctx("Could not write a file")?;
            } else {
                io::copy(&mut e, &mut f).map_err(bad)?;
            }
            // Private app data: executable bit is kept, group and world access is not.
            f.set_permissions(std::fs::Permissions::from_mode(if mode & 0o111 != 0 { 0o700 } else { 0o600 })).ctx("Could not set permissions")?;
            files.push(rel);
        }
    }
    Ok(files)
}

/// Extracts a zstd-compressed tar. Returns the files written, relative to `dest`.
pub fn extract_tzst(r: impl Read, dest: &Path, opt: &Options, cancel: &AtomicBool, progress: &mut dyn FnMut(u64)) -> Result<Vec<PathBuf>> {
    let m = Meter { r: io::BufReader::with_capacity(1 << 18, r), done: 0, report: progress, cancel };
    let z = ruzstd::decoding::StreamingDecoder::new(m).map_err(|e| Error::Io("The archive is damaged".into(), io::Error::other(e.to_string())))?;
    unpack(z, dest, opt, cancel)
}

fn add_dir<W: Write>(ar: &mut tar::Builder<W>, base: &Path, rel: &Path, cancel: &AtomicBool) -> Result<()> {
    let mut list: Vec<_> = std::fs::read_dir(base.join(rel)).ctx("Could not read the environment")?.flatten().collect();
    list.sort_by_key(|e| e.file_name());
    for e in list {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let r = rel.join(e.file_name());
        let m = e.metadata().ctx("Could not read the environment")?;
        if m.is_dir() {
            ar.append_dir(&r, base.join(&r)).ctx("Could not write the backup")?;
            add_dir(ar, base, &r, cancel)?;
        } else if m.is_file() {
            let mut f = std::fs::File::open(base.join(&r)).ctx("Could not read the environment")?;
            ar.append_file(&r, &mut f).ctx("Could not write the backup")?;
        }
        // Links are skipped: drive letters are recreated on restore.
    }
    Ok(())
}

/// Writes `dir` to a `.tar.gz`, through a temporary file so a failed backup leaves nothing behind.
pub fn backup_dir(dir: &Path, to: &Path, cancel: &AtomicBool) -> Result<()> {
    let tmp = to.with_extension("part");
    let run = || -> Result<()> {
        let f = std::fs::File::create(&tmp).ctx("Could not create the backup")?;
        let z = flate2::write::GzEncoder::new(io::BufWriter::new(f), flate2::Compression::fast());
        let mut ar = tar::Builder::new(z);
        add_dir(&mut ar, dir, Path::new(""), cancel)?;
        let z = ar.into_inner().ctx("Could not finish the backup")?;
        z.finish().and_then(|w| w.into_inner().map_err(|e| e.into_error())).and_then(|f| f.sync_all()).ctx("Could not finish the backup")
    };
    let r = run().and_then(|_| std::fs::rename(&tmp, to).ctx("Could not finish the backup"));
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}
pub fn restore_backup(from: impl Read, dest: &Path, cancel: &AtomicBool) -> Result<()> {
    unpack(flate2::read::GzDecoder::new(io::BufReader::new(from)), dest, &Options::default(), cancel).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tmp(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("winos-ar-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn header(kind: tar::EntryType, size: u64) -> tar::Header {
        let mut h = tar::Header::new_gnu();
        h.set_entry_type(kind);
        h.set_size(size);
        h.set_mode(0o755);
        h
    }
    #[test]
    fn relocation_keeps_length() {
        let mut d = b"\0/data/data/com.winlator/files\0com.winlator".to_vec();
        let n = d.len();
        assert_eq!(relocate(&mut d), 2);
        assert_eq!(d.len(), n);
        assert_eq!(d, b"\0/data/data/com.winosapp/files\0com.winosapp");
    }
    #[test]
    fn links_that_leave_the_root_are_dropped() {
        let d = tmp("link");
        let mut b = tar::Builder::new(vec![]);
        b.append_link(&mut header(tar::EntryType::Symlink, 0), "evil", "/etc").unwrap();
        b.append_link(&mut header(tar::EntryType::Symlink, 0), "a/up", "../../..").unwrap();
        b.append_link(&mut header(tar::EntryType::Symlink, 0), "a/ok", "../b").unwrap();
        b.append_data(&mut header(tar::EntryType::Regular, 2), "evil/x", &b"hi"[..]).unwrap();
        let files = unpack(&b.into_inner().unwrap()[..], &d, &Options::default(), &AtomicBool::new(false)).unwrap();
        assert_eq!(files, [PathBuf::from("evil/x")]);
        assert!(d.join("evil").is_dir() && !d.join("evil").is_symlink());
        assert!(!d.join("a/up").is_symlink() && d.join("a/ok").is_symlink());
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn parent_paths_are_refused() {
        let d = tmp("dotdot");
        let mut h = header(tar::EntryType::Regular, 1);
        h.as_old_mut().name[..6].copy_from_slice(b"../bad");
        h.set_cksum();
        let mut b = tar::Builder::new(vec![]);
        b.append(&h, &b"x"[..]).unwrap();
        assert!(unpack(&b.into_inner().unwrap()[..], &d, &Options::default(), &AtomicBool::new(false)).is_err());
        assert!(!d.parent().unwrap().join("bad").exists());
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn backup_round_trip_and_cancel() {
        let (src, out) = (tmp("bk-src"), tmp("bk-out"));
        std::fs::create_dir_all(src.join("prefix/drive_c")).unwrap();
        std::fs::write(src.join("prefix/drive_c/नोट.txt"), "data").unwrap();
        symlink("/", src.join("prefix/z:")).unwrap();
        let file = out.join("b.tar.gz");
        backup_dir(&src, &file, &AtomicBool::new(false)).unwrap();
        restore_backup(std::fs::File::open(&file).unwrap(), &out.join("r"), &AtomicBool::new(false)).unwrap();
        assert_eq!(std::fs::read_to_string(out.join("r/prefix/drive_c/नोट.txt")).unwrap(), "data");
        assert!(!out.join("r/prefix/z:").is_symlink());
        let c = out.join("c.tar.gz");
        assert!(matches!(backup_dir(&src, &c, &AtomicBool::new(true)), Err(Error::Cancelled)));
        assert!(!c.exists() && !c.with_extension("part").exists());
        std::fs::remove_dir_all(src).unwrap();
        std::fs::remove_dir_all(out).unwrap();
    }
}
