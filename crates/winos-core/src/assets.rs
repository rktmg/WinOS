//! Read access to files shipped with the app: a directory while developing, the APK on a phone.
use crate::{invalid, IoContext, Result};
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Take};
use std::path::{Path, PathBuf};

pub enum Assets {
    Dir(PathBuf),
    /// Uncompressed zip entries under `assets/`: name to `(offset, size)`.
    Apk {
        path: PathBuf,
        entries: HashMap<String, (u64, u64)>,
    },
}

fn u16le(b: &[u8], at: usize) -> usize {
    u16::from_le_bytes([b[at], b[at + 1]]) as usize
}
fn u32le(b: &[u8], at: usize) -> u64 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as u64
}

impl Assets {
    pub fn dir(p: impl Into<PathBuf>) -> Self {
        Self::Dir(p.into())
    }
    /// Indexes stored (uncompressed) assets of an APK through its central directory.
    pub fn apk(path: &Path) -> Result<Self> {
        const WHAT: &str = "Could not read the WinOS package";
        let mut f = File::open(path).ctx(WHAT)?;
        let len = f.metadata().ctx(WHAT)?.len();
        let tail_len = len.min(66_000);
        f.seek(SeekFrom::Start(len - tail_len)).ctx(WHAT)?;
        let mut tail = vec![];
        f.read_to_end(&mut tail).ctx(WHAT)?;
        let Some(e) = (0..tail.len().saturating_sub(21)).rev().find(|&i| tail[i..].starts_with(b"PK\x05\x06")) else {
            return invalid(WHAT);
        };
        let (size, at) = (u32le(&tail, e + 12), u32le(&tail, e + 16));
        if at + size > len {
            return invalid(WHAT);
        }
        f.seek(SeekFrom::Start(at)).ctx(WHAT)?;
        let mut cd = vec![0; size as usize];
        f.read_exact(&mut cd).ctx(WHAT)?;
        let mut entries = HashMap::new();
        let mut p = 0;
        while p + 46 <= cd.len() && cd[p..].starts_with(b"PK\x01\x02") {
            let (method, csize) = (u16le(&cd, p + 10), u32le(&cd, p + 20));
            let (n, x, c) = (u16le(&cd, p + 28), u16le(&cd, p + 30), u16le(&cd, p + 32));
            let head = u32le(&cd, p + 42);
            if p + 46 + n > cd.len() {
                break;
            }
            let name = String::from_utf8_lossy(&cd[p + 46..p + 46 + n]).into_owned();
            if let (0, Some(name)) = (method, name.strip_prefix("assets/")) {
                let mut h = [0u8; 30];
                f.seek(SeekFrom::Start(head)).and_then(|_| f.read_exact(&mut h)).ctx(WHAT)?;
                let data = head + 30 + u16le(&h, 26) as u64 + u16le(&h, 28) as u64;
                entries.insert(name.to_string(), (data, csize));
            }
            p += 46 + n + x + c;
        }
        Ok(Self::Apk { path: path.into(), entries })
    }
    /// Opens an asset; the second value is its size.
    pub fn open(&self, name: &str) -> Result<(Take<File>, u64)> {
        let missing = || format!("Missing runtime file: {name}");
        match self {
            Self::Dir(d) => {
                let f = File::open(d.join(name)).ctx(missing())?;
                let n = f.metadata().ctx(missing())?.len();
                Ok((f.take(n), n))
            }
            Self::Apk { path, entries } => {
                let Some(&(at, n)) = entries.get(name) else { return invalid(missing()) };
                let mut f = File::open(path).ctx(missing())?;
                f.seek(SeekFrom::Start(at)).ctx(missing())?;
                Ok((f.take(n), n))
            }
        }
    }
    pub fn read(&self, name: &str) -> Result<Vec<u8>> {
        let (mut r, n) = self.open(name)?;
        let mut v = Vec::with_capacity(n as usize);
        r.read_to_end(&mut v).ctx(format!("Could not read {name}"))?;
        Ok(v)
    }
    pub fn exists(&self, name: &str) -> bool {
        match self {
            Self::Dir(d) => d.join(name).is_file(),
            Self::Apk { entries, .. } => entries.contains_key(name),
        }
    }
}
