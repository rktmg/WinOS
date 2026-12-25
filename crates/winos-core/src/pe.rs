//! Reads Windows executables: architecture, version text, icon and a guess whether it installs something.
use crate::{invalid, IoContext, Result};
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PeInfo {
    pub arch: String,
    pub gui: bool,
    pub dotnet: bool,
    /// Lower-case names of the DLLs it is linked against.
    pub imports: Vec<String>,
    pub is_dll: bool,
    pub product: String,
    pub company: String,
    pub description: String,
    pub icon: Option<Icon>,
    pub installer: bool,
}
/// Straight-alpha RGBA.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Icon {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
    /// Set instead of `rgba` when the icon is stored as PNG.
    pub png: Vec<u8>,
}

struct B<'a>(&'a [u8]);
impl<'a> B<'a> {
    fn get(&self, at: usize, n: usize) -> Option<&'a [u8]> {
        self.0.get(at..at.checked_add(n)?)
    }
    fn u16(&self, at: usize) -> Option<u16> {
        Some(u16::from_le_bytes(self.get(at, 2)?.try_into().unwrap()))
    }
    fn u32(&self, at: usize) -> Option<u32> {
        Some(u32::from_le_bytes(self.get(at, 4)?.try_into().unwrap()))
    }
}
struct Image<'a> {
    b: B<'a>,
    /// `(virtual address, size, file offset)`
    sections: Vec<(u32, u32, u32)>,
    rsrc: usize,
}
impl<'a> Image<'a> {
    fn offset(&self, rva: u32) -> Option<usize> {
        self.sections.iter().find(|s| rva >= s.0 && rva - s.0 < s.1).map(|s| (rva - s.0 + s.2) as usize)
    }
    /// Entries of a resource directory: `(id or name offset, child offset, is directory)`.
    fn dir(&self, at: usize) -> Vec<(u32, usize, bool)> {
        let n = self.b.u16(at + 12).unwrap_or(0) as usize + self.b.u16(at + 14).unwrap_or(0) as usize;
        (0..n.min(4096))
            .filter_map(|i| {
                let e = at + 16 + i * 8;
                let (id, v) = (self.b.u32(e)?, self.b.u32(e + 4)?);
                Some((id, self.rsrc + (v & 0x7fff_ffff) as usize, v >> 31 != 0))
            })
            .collect()
    }
    fn leaf(&self, mut at: usize, mut is_dir: bool) -> Option<&'a [u8]> {
        for _ in 0..4 {
            if !is_dir {
                let (rva, n) = (self.b.u32(at)?, self.b.u32(at + 4)?);
                return self.b.get(self.offset(rva)?, n as usize);
            }
            let e = *self.dir(at).first()?;
            (at, is_dir) = (e.1, e.2);
        }
        None
    }
    fn resource(&self, ty: u32, id: Option<u32>) -> Option<&'a [u8]> {
        let t = self.dir(self.rsrc).into_iter().find(|e| e.0 == ty && e.2)?;
        let list = self.dir(t.1);
        let e = list.iter().find(|e| id.is_none_or(|i| e.0 == i))?;
        self.leaf(e.1, e.2)
    }
}

fn decode_dib(d: &[u8]) -> Option<Icon> {
    let b = B(d);
    let head = b.u32(0)? as usize;
    let (w, h, bpp) = (b.u32(4)? as usize, b.u32(8)? as usize / 2, b.u16(14)? as usize);
    if head < 40 || w == 0 || h == 0 || w > 512 || h > 512 || b.u32(16)? != 0 || !matches!(bpp, 1 | 4 | 8 | 24 | 32) {
        return None;
    }
    let colors = if bpp <= 8 {
        match b.u32(32)? as usize {
            0 => 1 << bpp,
            n => n.min(256),
        }
    } else {
        0
    };
    let pal = b.get(head, colors * 4)?;
    let (st, mst) = ((w * bpp).div_ceil(32) * 4, w.div_ceil(32) * 4);
    let px = b.get(head + colors * 4, st * h)?;
    let mask = b.get(head + colors * 4 + st * h, mst * h);
    let mut out = vec![0u8; w * h * 4];
    let mut any_alpha = false;
    for y in 0..h {
        let row = &px[(h - 1 - y) * st..][..st];
        for x in 0..w {
            let o = (y * w + x) * 4;
            let (bgr, a) = match bpp {
                32 => (&row[x * 4..x * 4 + 3], row[x * 4 + 3]),
                24 => (&row[x * 3..x * 3 + 3], 255),
                _ => {
                    let i = match bpp {
                        8 => row[x] as usize,
                        4 => (row[x / 2] >> (4 * (1 - x % 2)) & 15) as usize,
                        _ => (row[x / 8] >> (7 - x % 8) & 1) as usize,
                    };
                    (pal.get(i * 4..i * 4 + 3)?, 255)
                }
            };
            any_alpha |= bpp == 32 && a != 0;
            out[o..o + 4].copy_from_slice(&[bgr[2], bgr[1], bgr[0], a]);
        }
    }
    // 32-bit icons without any alpha, and all older formats, use the 1-bit mask.
    if bpp != 32 || !any_alpha {
        for y in 0..h {
            for x in 0..w {
                let hidden = mask.is_some_and(|m| m[(h - 1 - y) * mst + x / 8] >> (7 - x % 8) & 1 != 0);
                out[(y * w + x) * 4 + 3] = if hidden { 0 } else { 255 };
            }
        }
    }
    Some(Icon { w: w as u32, h: h as u32, rgba: out, png: vec![] })
}
fn decode_icon(d: &[u8]) -> Option<Icon> {
    if d.starts_with(b"\x89PNG") {
        let dim = |at: usize| Some(u32::from_be_bytes(d.get(at..at + 4)?.try_into().unwrap()));
        return Some(Icon { w: dim(16)?, h: dim(20)?, rgba: vec![], png: d.to_vec() });
    }
    decode_dib(d)
}
/// Icon directory entries: `(size, bits, id or offset, bytes)`.
fn icon_dir(g: &[u8], stride: usize) -> Vec<(u32, u16, u32, u32)> {
    let b = B(g);
    (0..b.u16(4).unwrap_or(0) as usize)
        .filter_map(|i| {
            let e = 6 + i * stride;
            let w = *g.get(e)? as u32;
            let id = if stride == 14 { b.u16(e + 12)? as u32 } else { b.u32(e + 12)? };
            Some((if w == 0 { 256 } else { w }, b.u16(e + 6)?, id, b.u32(e + 8)?))
        })
        .collect()
}
/// Best source for a 96 px tile: smallest icon at or above 96, otherwise the largest.
fn best_order(mut v: Vec<(u32, u16, u32, u32)>) -> Vec<(u32, u16, u32, u32)> {
    v.sort_by_key(|e| (if e.0 >= 96 { e.0 - 96 } else { 1000 - e.0 }, 64u16.saturating_sub(e.1)));
    v
}
pub fn parse_ico(d: &[u8]) -> Option<Icon> {
    if !d.starts_with(&[0, 0, 1, 0]) {
        return None;
    }
    best_order(icon_dir(d, 16)).into_iter().find_map(|e| decode_icon(d.get(e.2 as usize..(e.2 as usize).checked_add(e.3 as usize)?)?))
}

fn version_string(v: &[u8], key: &str) -> String {
    let needle: Vec<u8> = key.encode_utf16().chain([0]).flat_map(|u| u.to_le_bytes()).collect();
    let Some(i) = memchr::memmem::find(v, &needle) else { return String::new() };
    // Values start at the next 4-byte boundary measured from the start of the resource.
    let at = (i + needle.len()).next_multiple_of(4);
    let units: Vec<u16> = v.get(at..).unwrap_or(&[]).chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&u| u != 0).take(200).collect();
    String::from_utf16_lossy(&units).trim().to_string()
}

pub fn parse(d: &[u8]) -> Result<PeInfo> {
    const BAD: &str = "This is not a Windows program";
    let b = B(d);
    if !d.starts_with(b"MZ") {
        return invalid(BAD);
    }
    let head = || -> Option<(usize, u16, u16, u16, u16, u16, usize)> {
        let pe = b.u32(0x3c)? as usize;
        (b.get(pe, 4)? == b"PE\0\0").then_some(())?;
        let opt = pe + 24;
        Some((pe, b.u16(pe + 4)?, b.u16(pe + 6)?, b.u16(pe + 20)?, b.u16(pe + 22)?, b.u16(opt)?, opt))
    };
    let Some((_, machine, nsec, optsize, chars, magic, opt)) = head() else {
        return invalid("This is a 16-bit or DOS program, which WinOS cannot run");
    };
    let mut i = PeInfo {
        arch: match machine {
            0x14c => "x86".into(),
            0x8664 => "x64".into(),
            0xaa64 => "arm64".into(),
            0x1c0 | 0x1c4 => "arm".into(),
            m => format!("{m:#x}"),
        },
        gui: b.u16(opt + 68) == Some(2),
        is_dll: chars & 0x2000 != 0,
        ..PeInfo::default()
    };
    let dirs = opt + if magic == 0x20b { 112 } else { 96 };
    i.dotnet = b.u32(dirs + 14 * 8).unwrap_or(0) != 0;
    let table = opt + optsize as usize;
    let sections: Vec<_> = (0..nsec.min(96) as usize)
        .filter_map(|s| {
            let e = table + s * 40;
            Some((b.u32(e + 12)?, b.u32(e + 16)?.max(b.u32(e + 8)?), b.u32(e + 20)?))
        })
        .collect();
    let mut img = Image { b, sections, rsrc: 0 };
    let first = img.b.u32(dirs + 8).filter(|&r| r != 0).and_then(|r| img.offset(r));
    for at in (0..512).filter_map(|n| Some(first? + n * 20)) {
        let Some(name) = img.b.u32(at + 12).filter(|&r| r != 0).and_then(|r| img.offset(r)) else { break };
        let n: Vec<u8> = d.get(name..).unwrap_or(&[]).iter().copied().take(100).take_while(|&c| c != 0).collect();
        i.imports.push(String::from_utf8_lossy(&n).to_lowercase());
    }
    let rva = img.b.u32(dirs + 2 * 8).unwrap_or(0);
    if let Some(at) = img.offset(rva).filter(|_| rva != 0) {
        img.rsrc = at;
        if let Some(v) = img.resource(16, None) {
            i.product = version_string(v, "ProductName");
            i.company = version_string(v, "CompanyName");
            i.description = version_string(v, "FileDescription");
        }
        if let Some(g) = img.resource(14, None) {
            i.icon = best_order(icon_dir(g, 14)).into_iter().find_map(|e| decode_icon(img.resource(3, Some(e.2))?));
        }
    }
    let text = format!("{} {}", i.product, i.description).to_lowercase();
    let sig = |s: &[u8]| memchr::memmem::find(&d[..d.len().min(4 << 20)], s).is_some();
    i.installer =
        ["setup", "installer", "installation"].iter().any(|w| text.contains(w)) || sig(b"Inno Setup") || sig(b"Nullsoft.NSIS") || sig(b"NullsoftInst") || sig(b"InstallShield");
    Ok(i)
}
/// Reads at most the first 64 MB, which covers headers and resources of large self-extractors.
pub fn inspect(p: &Path) -> Result<PeInfo> {
    use std::io::Read;
    let mut d = vec![];
    std::fs::File::open(p).and_then(|f| f.take(64 << 20).read_to_end(&mut d)).ctx("Could not read the file")?;
    let mut i = parse(&d)?;
    let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    i.installer |= ["setup", "install", "redist"].iter().any(|w| name.contains(w)) && !name.contains("uninstall");
    Ok(i)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_other_files_with_a_clear_reason() {
        assert!(parse(b"\x7fELF").unwrap_err().to_string().contains("not a Windows program"));
        assert!(parse(&[b"MZ".to_vec(), vec![0; 100]].concat()).unwrap_err().to_string().contains("16-bit"));
    }
    #[test]
    fn truncated_input_never_panics() {
        // A header that points everywhere it can.
        let mut d = vec![0xffu8; 700];
        d[..2].copy_from_slice(b"MZ");
        d[0x3c..0x40].copy_from_slice(&64u32.to_le_bytes());
        d[64..68].copy_from_slice(b"PE\0\0");
        for n in 0..d.len() {
            let _ = parse(&d[..n]);
        }
        let _ = parse_ico(&[0, 0, 1, 0, 255, 255, 1, 2, 3]);
    }
    #[test]
    fn decodes_a_masked_icon() {
        // 2x2, 24 bpp, bottom-up, with the top-left pixel masked out.
        let mut d = vec![];
        for v in [40u32, 2, 4] {
            d.extend(v.to_le_bytes());
        }
        d.extend([1, 0, 24, 0]);
        d.resize(40, 0);
        d.extend([1, 2, 3, 4, 5, 6, 0, 0, 7, 8, 9, 10, 11, 12, 0, 0]);
        d.extend([0, 0, 0, 0, 0x80, 0, 0, 0]);
        let i = decode_dib(&d).unwrap();
        assert_eq!(&i.rgba[..8], &[9, 8, 7, 0, 12, 11, 10, 255]);
        assert_eq!(&i.rgba[8..12], &[3, 2, 1, 255]);
    }
}
