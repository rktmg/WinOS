use super::*;

static NO: AtomicBool = AtomicBool::new(false);
struct Dir(PathBuf);
impl Dir {
    fn new(n: &str) -> Self {
        let base = std::env::var_os("WINOS_TEST_DISK").map_or_else(std::env::temp_dir, PathBuf::from);
        let d = base.join(format!("winos-bk-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("env/prefix")).unwrap();
        std::fs::write(d.join("env/prefix/system.reg"), "WINE").unwrap();
        Self(d)
    }
    fn p(&self, n: &str) -> PathBuf {
        self.0.join(n)
    }
    fn put(&self, n: &str, data: &[u8]) -> PathBuf {
        let p = self.p("env").join(n);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, data).unwrap();
        p
    }
    fn backup(&self) -> Result<Summary> {
        create(&self.p("env"), &self.p("b.tar.gz"), &[(META, b"{}")], &NO, &|| Ok(()), &mut |_| {})
    }
    fn open(&self) -> File {
        File::open(self.p("b.tar.gz")).unwrap()
    }
    fn restore(&self) -> Result<Summary> {
        extract(self.open(), &self.p("out"), &NO, &mut |_| {})
    }
    fn leftovers(&self) -> bool {
        self.p("b.tar.gz").exists() || self.p("b.tar.part").exists()
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
/// Name, mode, size and hash of everything below a folder.
fn tree(d: &Path) -> BTreeMap<PathBuf, (u32, u64, String)> {
    fn walk(base: &Path, d: &Path, out: &mut BTreeMap<PathBuf, (u32, u64, String)>) {
        for e in std::fs::read_dir(d).unwrap() {
            let p = e.unwrap().path();
            let m = p.symlink_metadata().unwrap();
            let id = if m.is_symlink() {
                std::fs::read_link(&p).unwrap().display().to_string()
            } else if m.is_dir() {
                walk(base, &p, out);
                "folder".into()
            } else {
                let mut h = Sha256::new();
                let (mut f, mut b) = (File::open(&p).unwrap(), vec![0; 1 << 20]);
                while let Ok(n @ 1..) = f.read(&mut b) {
                    h.update(&b[..n]);
                }
                hex(&h.finalize())
            };
            out.insert(p.strip_prefix(base).unwrap().into(), (m.mode() & 0o777, if m.is_file() { m.len() } else { 0 }, id));
        }
    }
    let mut o = BTreeMap::new();
    walk(d, d, &mut o);
    o.remove(Path::new(META));
    o
}
fn noise(n: usize) -> Vec<u8> {
    let mut x = 88172645463325252u64;
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect()
}
/// A file with `data` at the start, a hole, and `data` at the end.
fn sparse(p: &Path, size: u64) {
    let mut f = File::create(p).unwrap();
    f.write_all(b"begin").unwrap();
    f.seek(SeekFrom::Start(size - 3)).unwrap();
    f.write_all(b"end").unwrap();
    f.sync_all().unwrap();
}

/// Returns the new contents of an entry, or nothing to leave it out.
type Change = dyn Fn(&str, Vec<u8>) -> Option<Vec<u8>>;
#[test]
fn everything_comes_back_identical() {
    use std::os::unix::ffi::OsStringExt;
    let d = Dir::new("all");
    d.put("prefix/drive_c/users/me/Documents/नोट.txt", "मेरो काम".as_bytes());
    d.put("prefix/drive_c/empty.txt", b"");
    d.put("prefix/drive_c/deep/a/b/c/d/e/f/g/data.bin", &noise(300_000));
    d.put(&format!("prefix/drive_c/{}/{}.txt", "long".repeat(40), "name".repeat(50)), b"x");
    d.put("prefix/drive_c/zeros.bin", &[0; 200_000]);
    std::fs::create_dir_all(d.p("env/prefix/drive_c/empty folder/inside")).unwrap();
    let odd = std::ffi::OsString::from_vec(b"prefix/drive_c/\xff\xfe.dat".to_vec());
    std::fs::write(d.p("env").join(odd), "not UTF-8").unwrap();
    for (n, m) in [("prefix/drive_c/ro.txt", 0o444), ("prefix/drive_c/run.sh", 0o755), ("prefix/drive_c/mine.txt", 0o640)] {
        std::fs::set_permissions(d.put(n, b"m"), std::fs::Permissions::from_mode(m)).unwrap();
    }
    symlink("users/me", d.p("env/prefix/drive_c/link")).unwrap();
    let s = d.backup().unwrap();
    assert!(s.left_out.is_empty() && !s.old);
    let r = d.restore().unwrap();
    assert_eq!((r.files, r.bytes), (s.files, s.bytes));
    assert_eq!(tree(&d.p("env")), tree(&d.p("out")));
    let time = |p: PathBuf| p.metadata().unwrap().mtime();
    assert_eq!(time(d.p("env/prefix/drive_c/empty.txt")), time(d.p("out/prefix/drive_c/empty.txt")));
}
#[test]
fn files_with_holes_are_kept_and_stay_small() {
    let d = Dir::new("sparse");
    let p = d.put("prefix/drive_c/disk.img", b"");
    sparse(&p, 50 << 20);
    let all = d.put("prefix/drive_c/only-hole.img", b"");
    File::options().write(true).open(&all).unwrap().set_len(9_000_001).unwrap();
    let s = d.backup().unwrap();
    assert!(s.bytes == (50 << 20) + 9_000_001 + 6 && s.data < 1 << 20, "{s:?}");
    d.restore().unwrap();
    assert_eq!(tree(&d.p("env")), tree(&d.p("out")));
    assert!(d.p("out/prefix/drive_c/disk.img").metadata().unwrap().blocks() * 512 < 1 << 20, "the hole takes no space");
}
/// The largest file of a backup used to be 1 GiB, noticed only while restoring.
#[test]
fn files_over_one_gigabyte_come_back() {
    let d = Dir::new("large");
    let p = d.put("prefix/drive_c/movie.bin", b"");
    // Real data at the start, in the middle and beyond 1 GiB; the rest are holes to spare the disk.
    let (mut f, part) = (File::create(&p).unwrap(), noise(1 << 20));
    for at in [0u64, 600 << 20, (1 << 30) + 12345] {
        f.seek(SeekFrom::Start(at)).unwrap();
        f.write_all(&part).unwrap();
    }
    drop(f);
    assert!(p.metadata().unwrap().len() > 1 << 30);
    d.backup().unwrap();
    d.restore().unwrap();
    assert_eq!(tree(&d.p("env")), tree(&d.p("out")));
}
/// As 0.3.0 wrote them: no list, and holes stored as "GNU sparse" entries, which it could not read back.
fn old_backup(d: &Dir) {
    let z = flate2::write::GzEncoder::new(File::create(d.p("b.tar.gz")).unwrap(), flate2::Compression::fast());
    let mut ar = tar::Builder::new(z);
    for (rel, _) in tree(&d.p("env")) {
        let from = d.p("env").join(&rel);
        if from.is_dir() { ar.append_dir(&rel, &from) } else { ar.append_file(&rel, &mut File::open(&from).unwrap()) }.unwrap();
    }
    ar.into_inner().unwrap().finish().unwrap();
}
#[test]
fn backups_of_older_versions_still_restore_with_their_holes() {
    let d = Dir::new("old");
    d.put("prefix/drive_c/a/note.txt", b"keep me");
    sparse(&d.put("prefix/drive_c/db.bin", b""), 8 << 20);
    old_backup(&d);
    assert!(verify(d.open(), &NO, &mut |_| {}).unwrap().old);
    assert!(d.restore().unwrap().old);
    assert_eq!(tree(&d.p("env")), tree(&d.p("out")));
}
#[test]
fn damage_is_always_noticed() {
    let d = Dir::new("damage");
    d.put("prefix/drive_c/data.bin", &noise(150_000));
    d.put("prefix/drive_c/text.txt", &b"some text ".repeat(500));
    d.backup().unwrap();
    let good = std::fs::read(d.p("b.tar.gz")).unwrap();
    verify(d.open(), &NO, &mut |_| {}).unwrap();
    let check = |data: &[u8], what: &str| {
        std::fs::write(d.p("b.tar.gz"), data).unwrap();
        let e = verify(d.open(), &NO, &mut |_| {}).expect_err(what).to_string();
        assert!(e.contains("damaged"), "{what}: {e}");
    };
    for i in 1..40 {
        check(&good[..good.len() * i / 40], "cut off");
    }
    check(&good[..good.len() - 1], "one byte short");
    for i in 0..60 {
        let mut b = good.clone();
        let at = 10 + (b.len() - 11) * i / 60;
        b[at] ^= 0x10;
        check(&b, &format!("changed byte {at}"));
    }
    check(b"", "empty");
    check(b"PK\x03\x04 not a backup", "another file");
}
/// Valid compression, but the contents do not agree with the list.
#[test]
fn contents_must_match_the_list() {
    let d = Dir::new("list");
    d.put("prefix/a.txt", b"aaaa");
    d.put("prefix/b.txt", b"bbbb");
    d.backup().unwrap();
    let rewrite = |f: &Change, again: Option<&str>| {
        let mut from = tar::Archive::new(flate2::read::GzDecoder::new(d.open()));
        let mut to = tar::Builder::new(flate2::write::GzEncoder::new(vec![], flate2::Compression::fast()));
        for e in from.entries().unwrap() {
            let mut e = e.unwrap();
            let (n, mut h, mut b) = (e.path().unwrap().display().to_string(), e.header().clone(), vec![]);
            e.read_to_end(&mut b).unwrap();
            let Some(b) = f(&n, b) else { continue };
            h.set_size(b.len() as u64);
            for _ in 0..1 + (again == Some(&n)) as usize {
                to.append_data(&mut h, &n, &b[..]).unwrap();
            }
        }
        let p = d.p("changed");
        std::fs::write(&p, to.into_inner().unwrap().finish().unwrap()).unwrap();
        verify(File::open(p).unwrap(), &NO, &mut |_| {}).map_err(|e| e.to_string())
    };
    rewrite(&|_, b| Some(b), None).unwrap();
    let e = rewrite(&|n, b| Some(if n == "prefix/a.txt" { b"axaa".to_vec() } else { b }), None).unwrap_err();
    assert!(e.contains("the content of prefix/a.txt is wrong"), "{e}");
    let e = rewrite(&|n, b| (n != "prefix/b.txt").then_some(b), None).unwrap_err();
    assert!(e.contains("prefix/b.txt is missing"), "{e}");
    assert!(rewrite(&|_, b| Some(b), Some("prefix/b.txt")).unwrap_err().contains("twice"));
    let e = rewrite(&|n, b| Some(if n == LIST { String::from_utf8(b).unwrap().replace("\"format\":1", "\"format\":9").into_bytes() } else { b }), None).unwrap_err();
    assert!(e.contains("newer version"), "{e}");
}
#[test]
fn unsafe_entries_are_refused() {
    let d = Dir::new("unsafe");
    let make = |f: &dyn Fn(&mut tar::Builder<flate2::write::GzEncoder<File>>)| {
        let mut ar = tar::Builder::new(flate2::write::GzEncoder::new(File::create(d.p("b.tar.gz")).unwrap(), flate2::Compression::fast()));
        f(&mut ar);
        ar.into_inner().unwrap().finish().unwrap();
        let r = d.restore().map_err(|e| e.to_string());
        let _ = std::fs::remove_dir_all(d.p("out"));
        r
    };
    let up = make(&|ar| {
        let mut h = header(tar::EntryType::Regular, 1, 0o600, 0);
        h.as_old_mut().name[..6].copy_from_slice(b"../bad");
        h.set_cksum();
        ar.append(&h, &b"x"[..]).unwrap();
    });
    assert!(up.unwrap_err().contains("unsafe path") && !d.p("bad").exists());
    for t in ["/etc", "../../.."] {
        assert!(make(&|ar| ar.append_link(&mut header(tar::EntryType::Symlink, 0, 0o777, 0), "a/l", t).unwrap()).unwrap_err().contains("unsafe link"));
    }
    assert!(make(&|ar| ar.append_link(&mut header(tar::EntryType::Link, 0, 0o600, 0), "hard", "a").unwrap()).unwrap_err().contains("unknown kind"));
}
#[test]
fn nothing_is_left_out_without_a_word() {
    let d = Dir::new("left");
    d.put("prefix/dosdevices/x", b"");
    symlink("/", d.p("env/prefix/dosdevices/z:")).unwrap();
    symlink("/sdcard/Work", d.p("env/prefix/Work")).unwrap();
    let s = d.backup().unwrap();
    assert_eq!(s.left_out, ["prefix/Work (link to /sdcard/Work)"], "drive letters are made again, other links are named");
    // SAFETY: plain libc calls without preconditions.
    if unsafe { libc::geteuid() } != 0 {
        std::fs::remove_file(d.p("b.tar.gz")).unwrap();
        std::fs::set_permissions(d.put("prefix/secret.txt", b"x"), std::fs::Permissions::from_mode(0o000)).unwrap();
        assert!(d.backup().unwrap_err().to_string().contains("prefix/secret.txt"));
        assert!(!d.leftovers());
    }
}
#[test]
fn a_file_that_changes_meanwhile_is_an_error() {
    let d = Dir::new("change");
    let p = d.put("prefix/log.txt", &noise(1 << 20));
    let r = create(&d.p("env"), &d.p("b.tar.gz"), &[], &NO, &|| Ok(()), &mut |_| File::options().write(true).open(&p).unwrap().set_len(5).unwrap());
    let e = r.unwrap_err().to_string();
    assert!(e.contains("log.txt") && e.contains("changed"), "{e}");
    assert!(!d.leftovers());
}
#[test]
fn cancelling_a_backup_leaves_no_file_at_any_moment() {
    let d = Dir::new("cancel");
    d.put("prefix/a.bin", &noise(3 << 20));
    sparse(&d.put("prefix/b.bin", b""), 100 << 20);
    let before = tree(&d.p("env"));
    for at in [0.0, 0.01, 0.3, 0.69, 0.75, 0.95, 1.0] {
        let c = AtomicBool::new(false);
        let r = create(&d.p("env"), &d.p("b.tar.gz"), &[], &c, &|| Ok(()), &mut |p| c.store(p >= at, Ordering::Relaxed));
        assert!(matches!(r, Err(Error::Cancelled)), "at {at}: {r:?}");
        assert!(!d.leftovers(), "at {at}");
    }
    // The last moment, after everything was written and checked.
    let r = create(&d.p("env"), &d.p("b.tar.gz"), &[], &NO, &|| Err(Error::Cancelled), &mut |_| {});
    assert!(matches!(r, Err(Error::Cancelled)) && !d.leftovers());
    assert_eq!(tree(&d.p("env")), before);
}
#[test]
fn cancelling_a_restore_stops() {
    let d = Dir::new("rcancel");
    d.put("prefix/a.bin", &noise(3 << 20));
    d.backup().unwrap();
    for at in [0.0, 0.4, 0.9] {
        let c = AtomicBool::new(false);
        assert!(matches!(verify(d.open(), &c, &mut |p| c.store(p >= at, Ordering::Relaxed)), Err(Error::Cancelled)));
        let c = AtomicBool::new(false);
        assert!(matches!(extract(d.open(), &d.p("out"), &c, &mut |p| c.store(p >= at, Ordering::Relaxed)), Err(Error::Cancelled)));
        let _ = std::fs::remove_dir_all(d.p("out"));
    }
}
#[test]
fn an_existing_backup_is_never_replaced() {
    let d = Dir::new("exists");
    std::fs::write(d.p("b.tar.gz"), "older").unwrap();
    assert!(d.backup().is_err());
    assert_eq!(std::fs::read(d.p("b.tar.gz")).unwrap(), b"older");
}
/// Needs a small file system: `WINOS_TEST_DISK=/mnt/small cargo test -p winos-core -- --ignored full_disk`.
#[test]
#[ignore = "needs a disk of about 20 MB in WINOS_TEST_DISK"]
fn full_disk() {
    let d = Dir::new("full");
    d.put("prefix/a.bin", &noise(12 << 20));
    let e = d.backup().unwrap_err().to_string();
    assert!(e.contains("not enough free storage"), "{e}");
    assert!(!d.leftovers());
    // A small backup of something large: 10 MB that compress well.
    d.put("prefix/a.bin", &b"0123456789abcdef".repeat(700_000));
    d.backup().unwrap();
    let e = d.restore().unwrap_err().to_string();
    assert!(e.contains("not enough free storage"), "{e}");
}
