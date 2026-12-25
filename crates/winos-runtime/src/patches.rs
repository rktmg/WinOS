//! Small corrections to the bundled Wine files, made in place after installation.
//! They are also applied before each start, so an existing installation gets them without a new setup.
use winos_core::paths::Paths;
use winos_core::{IoContext, Result};

struct Patch {
    file: &'static str,
    /// `(offset, original bytes, new bytes)`; everything must match or nothing is written.
    edits: &'static [(usize, &'static [u8], &'static [u8])],
}

/// Wine 10.10, `dlls/winealsa.drv/alsa.c`, `map_channels`: the channel map has 32 entries, but the
/// loop writes one per requested channel. Programs that ask for more, such as those made with JUCE,
/// overwrote the stack and crashed. More than 32 channels now takes the path without a map, and the
/// caller then answers "not supported". Same change as source: `third_party/wine/winealsa-channel-limit.patch`.
const PATCHES: [Patch; 1] = [Patch {
    file: "opt/wine/lib/wine/x86_64-unix/winealsa.so",
    edits: &[
        // Padding before the function: sub $0x28,%rsp; cmpw $32,2(%rsi); jmp to the next edit.
        (0x75b4, &[0x66, 0x66, 0x2e, 0x0f, 0x1f, 0x84, 0, 0, 0, 0, 0, 0x90], &[0x48, 0x83, 0xec, 0x28, 0x66, 0x83, 0x7e, 0x02, 0x20, 0xeb, 0xa7, 0x90]),
        // Other padding: ja to the path without a map; jmp back into the function.
        (0x7566, &[0x66, 0x2e, 0x0f, 0x1f, 0x84, 0, 0, 0, 0, 0], &[0x0f, 0x87, 0x64, 0x02, 0, 0, 0xeb, 0x66, 0x90, 0x90]),
        // sub $0x28,%rsp is replaced by the jump to the first edit.
        (0x75d0, &[0x48, 0x83, 0xec, 0x28], &[0xeb, 0xe2, 0x90, 0x90]),
    ],
}];

fn edit(data: &mut [u8], p: &Patch) -> bool {
    let is = |d: &[u8], at: usize, b: &[u8]| d.get(at..at + b.len()) == Some(b);
    if !p.edits.iter().all(|e| is(data, e.0, e.1)) {
        return false;
    }
    p.edits.iter().for_each(|e| data[e.0..e.0 + e.2.len()].copy_from_slice(e.2));
    true
}

/// Applies what is still missing. A file with other contents (another Wine) is left alone.
pub fn apply(p: &Paths) -> Result<()> {
    const E: &str = "Could not update a Wine file";
    for c in &PATCHES {
        let f = p.rootfs().join(c.file);
        let Ok(mut d) = std::fs::read(&f) else { continue };
        if edit(&mut d, c) {
            // A new file, because a running program may still have the old one mapped.
            let tmp = f.with_extension("new");
            std::fs::write(&tmp, d).ctx(E)?;
            std::fs::set_permissions(&tmp, std::fs::metadata(&f).ctx(E)?.permissions()).ctx(E)?;
            std::fs::rename(tmp, f).ctx(E)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn jumps_land_where_the_comments_say() {
        let e = PATCHES[0].edits;
        let short = |at: usize, d: u8| (at as i64 + 2 + (d as i8) as i64) as usize;
        assert_eq!(short(0x75d0, e[2].2[1]), e[0].0);
        assert_eq!(short(e[0].0 + 9, e[0].2[10]), e[1].0);
        assert_eq!(e[1].0 + 6 + i32::from_le_bytes(e[1].2[2..6].try_into().unwrap()) as usize, 0x77d0);
        assert_eq!(short(e[1].0 + 6, e[1].2[7]), 0x75d4);
        assert!(e.iter().all(|x| x.1.len() == x.2.len()));
    }
    #[test]
    fn applies_once_and_leaves_other_files_alone() {
        let base = std::env::temp_dir().join(format!("winos-patch-{}", std::process::id()));
        let (p, c) = (Paths::new(&base), &PATCHES[0]);
        let f = p.rootfs().join(c.file);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        let mut d = vec![7u8; 0x8000];
        std::fs::write(&f, &d).unwrap();
        apply(&p).unwrap();
        assert_eq!(std::fs::read(&f).unwrap(), d);
        c.edits.iter().for_each(|e| d[e.0..e.0 + e.1.len()].copy_from_slice(e.1));
        std::fs::write(&f, &d).unwrap();
        for _ in 0..2 {
            apply(&p).unwrap();
            let n = std::fs::read(&f).unwrap();
            assert!(c.edits.iter().all(|e| &n[e.0..e.0 + e.2.len()] == e.2) && n.len() == d.len());
        }
        std::fs::remove_dir_all(base).unwrap();
    }
}
