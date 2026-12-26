//! Environment backups: a `.tar.gz` that ends with a list of every file, its size and its SHA-256.
//!
//! A backup counts as made only after it was read back and compared with that list. Nothing is left
//! out without a word: what cannot be saved is an error, or named in [`Summary::left_out`].
//! Backups of WinOS 0.3.0 and older have no list; they are still read, protected by the checksum of gzip.
use crate::paths::join_inside;
use crate::{invalid, Error, IoContext, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// Last entry of a backup.
const LIST: &str = "winos-manifest.json";
/// Name and programs of the environment. Written by the caller, never read from the folder.
pub const META: &str = "winos-env.json";
const FORMAT: u32 = 1;
const MAX_LIST: u64 = 512 << 20;
const BLOCK: usize = 64 << 10;

pub type Progress<'a> = &'a mut dyn FnMut(f32);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    pub files: u64,
    /// Sum of the file sizes.
    pub bytes: u64,
    /// Space needed on disk; long runs of zeros need none.
    pub data: u64,
    /// Made before backups had a list of checksums.
    pub old: bool,
    /// Links to places outside the environment, and devices. Their targets are not part of a backup.
    pub left_out: Vec<String>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Entry {
    size: u64,
    sha256: String,
}
/// Everything in a backup, by name.
#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct List {
    format: u32,
    files: BTreeMap<String, Entry>,
    folders: BTreeSet<String>,
    links: BTreeMap<String, String>,
}

fn cancelled(c: &AtomicBool) -> Result<()> {
    if c.load(Ordering::Relaxed) {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}
/// A failed write, with a plain sentence when the disk is full.
fn write_error(e: io::Error) -> Error {
    if matches!(e.raw_os_error(), Some(libc::ENOSPC | libc::EDQUOT)) {
        Error::Invalid("There is not enough free storage. Free some space and try again".into())
    } else {
        Error::Io("Could not write a file".into(), e)
    }
}
fn damaged(e: impl std::fmt::Display) -> Error {
    Error::Invalid(format!("This backup is damaged or incomplete ({e})"))
}
/// A file name as text. Names that are not UTF-8 stay distinct; NUL cannot occur in a real name.
fn key(p: &Path) -> String {
    p.to_str().map_or_else(|| format!("\0{}", hex(p.as_os_str().as_bytes())), str::to_string)
}
fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}
/// Whether a link at `at` (relative to the root) points to something inside the root.
fn stays_inside(at: &Path, target: &Path) -> bool {
    let mut depth = at.components().count() as i32 - 1;
    target.components().all(|c| {
        match c {
            Component::Normal(_) => depth += 1,
            Component::ParentDir => depth -= 1,
            Component::CurDir => {}
            _ => return false,
        }
        depth >= 0
    })
}

// ---- writing ---------------------------------------------------------------

enum Kind {
    Folder,
    File(u64),
    Link(PathBuf),
}
struct Item {
    rel: PathBuf,
    kind: Kind,
    mode: u32,
    mtime: i64,
}
fn scan(base: &Path, rel: &Path, out: &mut Vec<Item>, left_out: &mut Vec<String>, cancel: &AtomicBool) -> Result<()> {
    let what = || format!("Could not read {}", if rel.as_os_str().is_empty() { "the environment".into() } else { rel.display().to_string() });
    let mut names = std::fs::read_dir(base.join(rel)).ctx(what())?.map(|e| e.map(|e| e.file_name())).collect::<io::Result<Vec<_>>>().ctx(what())?;
    names.sort();
    for n in names {
        cancelled(cancel)?;
        let r = rel.join(&n);
        if rel.as_os_str().is_empty() && (n == META || n == LIST) {
            continue; // Left there by an earlier version; written fresh.
        }
        let m = base.join(&r).symlink_metadata().ctx(format!("Could not read {}", r.display()))?;
        let kind = if m.is_dir() {
            Kind::Folder
        } else if m.is_file() {
            Kind::File(m.len())
        } else if rel == Path::new("prefix/dosdevices") {
            continue; // Drive letters and ports are made again at every start.
        } else if m.is_symlink() {
            let t = std::fs::read_link(base.join(&r)).ctx(format!("Could not read {}", r.display()))?;
            if !stays_inside(&r, &t) {
                left_out.push(format!("{} (link to {})", r.display(), t.display()));
                continue;
            }
            Kind::Link(t)
        } else {
            left_out.push(format!("{} (not a file)", r.display()));
            continue;
        };
        let dir = matches!(kind, Kind::Folder);
        out.push(Item { rel: r.clone(), kind, mode: m.mode() & 0o777, mtime: m.mtime() });
        if dir {
            scan(base, &r, out, left_out, cancel)?;
        }
    }
    Ok(())
}
/// Counts and hashes what passes through, reports it and stops when cancelled.
struct Watch<'a, R> {
    r: R,
    n: u64,
    hash: Sha256,
    report: &'a mut dyn FnMut(u64),
    cancel: &'a AtomicBool,
}
impl<'a, R: Read> Watch<'a, R> {
    fn new(r: R, cancel: &'a AtomicBool, report: &'a mut dyn FnMut(u64)) -> Self {
        Self { r, n: 0, hash: Sha256::new(), report, cancel }
    }
}
impl<R: Read> Read for Watch<'_, R> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        if self.cancel.load(Ordering::Relaxed) {
            // Not `Interrupted`: that kind means "try again" and would never end.
            return Err(io::Error::other("cancelled"));
        }
        let n = self.r.read(b)?;
        self.hash.update(&b[..n]);
        self.n += n as u64;
        (self.report)(n as u64);
        Ok(n)
    }
}
fn header(kind: tar::EntryType, size: u64, mode: u32, mtime: i64) -> tar::Header {
    let mut h = tar::Header::new_gnu();
    h.set_entry_type(kind);
    h.set_size(size);
    h.set_mode(mode);
    h.set_mtime(mtime.max(0) as u64);
    h
}
type Archive = tar::Builder<flate2::write::GzEncoder<io::BufWriter<File>>>;

fn write(ar: &mut Archive, dir: &Path, items: &[Item], extra: &[(&str, &[u8])], cancel: &AtomicBool, report: &mut dyn FnMut(u64)) -> Result<List> {
    let mut list = List { format: FORMAT, ..List::default() };
    for (name, data) in extra {
        ar.append_data(&mut header(tar::EntryType::Regular, data.len() as u64, 0o600, 0), name, *data).map_err(write_error)?;
        list.files.insert(name.to_string(), Entry { size: data.len() as u64, sha256: hex(&Sha256::digest(data)) });
    }
    for i in items {
        cancelled(cancel)?;
        let (from, name) = (dir.join(&i.rel), i.rel.display());
        match &i.kind {
            Kind::Folder => {
                ar.append_data(&mut header(tar::EntryType::Directory, 0, i.mode, i.mtime), &i.rel, io::empty()).map_err(write_error)?;
                list.folders.insert(key(&i.rel));
            }
            Kind::Link(t) => {
                ar.append_link(&mut header(tar::EntryType::Symlink, 0, 0o777, i.mtime), &i.rel, t).map_err(write_error)?;
                list.links.insert(key(&i.rel), key(t));
            }
            Kind::File(size) => {
                let f = File::open(&from).ctx(format!("Could not read {name}"))?;
                // Read as ordinary data, holes included, so that every reader finds a normal file.
                let mut w = Watch::new(f.take(*size), cancel, report);
                let r = ar.append_data(&mut header(tar::EntryType::Regular, *size, i.mode, i.mtime), &i.rel, &mut w);
                cancelled(cancel)?;
                r.map_err(write_error)?;
                let now = from.symlink_metadata().ctx(format!("Could not read {name}"))?;
                if w.n != *size || now.len() != *size || now.mtime() != i.mtime {
                    return invalid(format!("{name} changed while the backup was made. Try again"));
                }
                list.files.insert(key(&i.rel), Entry { size: *size, sha256: hex(&w.hash.finalize()) });
            }
        }
    }
    let data = serde_json::to_vec(&list).map_err(io::Error::other).map_err(write_error)?;
    ar.append_data(&mut header(tar::EntryType::Regular, data.len() as u64, 0o600, 0), LIST, &data[..]).map_err(write_error)?;
    Ok(list)
}
/// Saves `dir` to the new file `to`, and `extra` with it. The file appears under its name only when it
/// is complete and was read back without a difference; until then, and after any failure, there is none.
/// `commit` is called right before that. It fails when the task was cancelled.
pub fn create(dir: &Path, to: &Path, extra: &[(&str, &[u8])], cancel: &AtomicBool, commit: &dyn Fn() -> Result<()>, pr: Progress) -> Result<Summary> {
    if to.exists() {
        return invalid("A backup with this name exists already");
    }
    let tmp = to.with_extension("part");
    let mut run = || -> Result<Summary> {
        let (mut items, mut left_out) = (vec![], vec![]);
        scan(dir, Path::new(""), &mut items, &mut left_out, cancel)?;
        let total: u64 = items.iter().map(|i| if let Kind::File(n) = i.kind { n } else { 0 }).sum();
        let f = File::create(&tmp).map_err(write_error)?;
        let mut ar = tar::Builder::new(flate2::write::GzEncoder::new(io::BufWriter::new(f), flate2::Compression::fast()));
        let mut done = 0u64;
        let list = write(&mut ar, dir, &items, extra, cancel, &mut |n| {
            done += n;
            pr(done as f32 / total.max(1) as f32 * 0.7)
        })?;
        let w = ar.into_inner().and_then(|z| z.finish()).map_err(write_error)?;
        w.into_inner().map_err(|e| write_error(e.into_error()))?.sync_all().map_err(write_error)?;
        // Read it back: only this proves that the file on the disk is good.
        let f = File::open(&tmp).ctx("Could not check the backup")?;
        let (seen, sum) = read(f, None, cancel, &mut |p| pr(0.7 + p * 0.3))?;
        if seen != list {
            return invalid("The backup does not match the environment and was discarded. Try again");
        }
        cancelled(cancel)?;
        commit()?;
        std::fs::rename(&tmp, to).map_err(write_error)?;
        sync_folder(to);
        Ok(Summary { left_out, ..sum })
    };
    let r = run();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}
/// Makes a rename survive a power loss, where the file system supports it.
pub fn sync_folder(file: &Path) {
    if let Some(d) = file.parent().and_then(|d| File::open(d).ok()) {
        let _ = d.sync_all();
    }
}

// ---- reading ---------------------------------------------------------------

/// Copies one file and leaves holes for long runs of zeros. Returns the bytes that need space.
fn store(r: &mut impl Read, mut to: Option<&mut File>, size: u64, cancel: &AtomicBool) -> Result<(u64, u64)> {
    let (mut b, mut n, mut data) = (vec![0u8; BLOCK], 0u64, 0u64);
    loop {
        let mut k = 0;
        while k < BLOCK {
            match r.read(&mut b[k..]) {
                Ok(0) => break,
                Ok(x) => k += x,
                Err(_) if cancel.load(Ordering::Relaxed) => return Err(Error::Cancelled),
                Err(e) => return Err(damaged(e)),
            }
        }
        cancelled(cancel)?;
        if k == 0 {
            break;
        }
        n += k as u64;
        let empty = b[..k].iter().all(|b| *b == 0);
        data += if empty { 0 } else { k as u64 };
        if let Some(f) = &mut to {
            if empty { f.seek(SeekFrom::Current(k as i64)).map(|_| ()) } else { f.write_all(&b[..k]) }.map_err(write_error)?;
        }
    }
    if n != size {
        return Err(damaged("a file is cut off"));
    }
    if let Some(f) = to {
        f.set_len(n).map_err(write_error)?;
    }
    Ok((n, data))
}
fn read(f: File, dest: Option<&Path>, cancel: &AtomicBool, pr: Progress) -> Result<(List, Summary)> {
    let len = f.metadata().map_or(0, |m| m.len());
    let mut done = 0u64;
    let mut count = |n: u64| {
        done += n;
        pr(done as f32 / done.max(len).max(1) as f32)
    };
    let bad = |e: io::Error| if cancel.load(Ordering::Relaxed) { Error::Cancelled } else { damaged(e) };
    let mut ar = tar::Archive::new(flate2::read::GzDecoder::new(io::BufReader::with_capacity(BLOCK, Plain { r: f, report: &mut count, cancel })));
    let (mut seen, mut sum, mut stored) = (List { format: FORMAT, ..List::default() }, Summary::default(), None);
    let mut folders: Vec<(PathBuf, u32)> = vec![];
    let mut links: Vec<(PathBuf, PathBuf)> = vec![];
    if let Some(d) = dest {
        std::fs::create_dir_all(d).map_err(write_error)?;
    }
    for e in ar.entries().map_err(bad)? {
        let mut e = e.map_err(bad)?;
        if stored.is_some() {
            return Err(damaged("data after the end"));
        }
        let rel: PathBuf = e.path().map_err(bad)?.components().collect();
        let Some(to) = join_inside(dest.unwrap_or(Path::new("")), &rel).filter(|_| !rel.as_os_str().is_empty()) else {
            return Err(damaged(format!("unsafe path {}", rel.display())));
        };
        let (kind, size, name) = (e.header().entry_type(), e.size(), key(&rel));
        let mode = e.header().mode().map_err(bad)? & 0o777;
        let mtime = e.header().mtime().unwrap_or(0);
        if rel == Path::new(LIST) {
            let mut b = vec![];
            e.by_ref().take(MAX_LIST).read_to_end(&mut b).map_err(bad)?;
            stored = Some(serde_json::from_slice::<List>(&b).map_err(damaged)?);
            continue;
        }
        if seen.files.contains_key(&name) || seen.folders.contains(&name) || seen.links.contains_key(&name) {
            return Err(damaged(format!("{} appears twice", rel.display())));
        }
        if let Some(d) = to.parent().filter(|_| dest.is_some()) {
            std::fs::create_dir_all(d).map_err(write_error)?;
        }
        if kind.is_dir() {
            if dest.is_some() {
                std::fs::create_dir_all(&to).map_err(write_error)?;
            }
            seen.folders.insert(name);
            folders.push((to, mode));
        } else if kind.is_symlink() {
            let t = e.link_name().map_err(bad)?.ok_or_else(|| damaged("a link without a target"))?.into_owned();
            if !stays_inside(&rel, &t) {
                return Err(damaged(format!("unsafe link {}", rel.display())));
            }
            seen.links.insert(name, key(&t));
            links.push((to, t));
        // Older versions stored files with holes in a form of their own and did not read it back.
        } else if kind.is_file() || kind.is_gnu_sparse() {
            let mut out = match dest {
                // Every name is new, and links come last, so nothing outside `dest` can be reached.
                Some(_) => Some(File::options().write(true).create_new(true).open(&to).map_err(write_error)?),
                None => None,
            };
            let mut none = |_| {};
            let mut w = Watch::new(&mut e, cancel, &mut none);
            let (n, data) = store(&mut w, out.as_mut(), size, cancel)?;
            seen.files.insert(name, Entry { size: n, sha256: hex(&w.hash.finalize()) });
            (sum.files, sum.bytes, sum.data) = (sum.files + 1, sum.bytes + n, sum.data + data);
            if let Some(f) = out {
                let _ = f.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(mtime));
                f.set_permissions(std::fs::Permissions::from_mode(mode | 0o400)).map_err(write_error)?;
            }
        } else {
            return Err(damaged(format!("unknown kind of entry: {}", rel.display())));
        }
    }
    // Reading to the very end also checks the checksum of the compression.
    io::copy(&mut ar.into_inner(), &mut io::sink()).map_err(bad)?;
    match stored {
        Some(l) if l.format > FORMAT => return invalid("This backup was made by a newer version of WinOS"),
        Some(l) if l != seen => return Err(damaged(difference(&l, &seen))),
        Some(_) => {}
        None => sum.old = true,
    }
    if dest.is_some() {
        for (at, t) in links {
            symlink(t, at).map_err(write_error)?;
        }
        // Last and from the inside out, because a folder may be read-only. The owner keeps access.
        for (d, mode) in folders.iter().rev() {
            std::fs::set_permissions(d, std::fs::Permissions::from_mode(mode | 0o700)).map_err(write_error)?;
        }
    }
    Ok((seen, sum))
}
fn difference(want: &List, got: &List) -> String {
    let name = |k: &String| k.trim_start_matches('\0').to_string();
    if let Some((k, _)) = want.files.iter().find(|(k, v)| got.files.get(*k) != Some(v)) {
        return if got.files.contains_key(k) { format!("the content of {} is wrong", name(k)) } else { format!("{} is missing", name(k)) };
    }
    "its contents do not match its list".into()
}
/// Reports what was read and stops when cancelled.
struct Plain<'a, R> {
    r: R,
    report: &'a mut dyn FnMut(u64),
    cancel: &'a AtomicBool,
}
impl<R: Read> Read for Plain<'_, R> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(io::Error::other("cancelled"));
        }
        let n = self.r.read(b)?;
        (self.report)(n as u64);
        Ok(n)
    }
}
/// Reads a whole backup without writing anything.
pub fn verify(f: File, cancel: &AtomicBool, pr: Progress) -> Result<Summary> {
    read(f, None, cancel, pr).map(|r| r.1)
}
/// Unpacks a backup into the new folder `dest` and checks it again on the way.
pub fn extract(f: File, dest: &Path, cancel: &AtomicBool, pr: Progress) -> Result<Summary> {
    read(f, Some(dest), cancel, pr).map(|r| r.1)
}

#[cfg(test)]
#[path = "backup_tests.rs"]
mod tests;
