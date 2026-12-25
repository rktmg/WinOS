//! Reads the target of Windows shortcuts, to find what an installer added.
fn u16le(d: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(d.get(at..at + 2)?.try_into().ok()?) as usize)
}
fn u32le(d: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?) as usize)
}
fn ansi(d: &[u8]) -> String {
    d.iter().take_while(|&&b| b != 0).map(|&b| b as char).collect()
}
fn wide(d: &[u8]) -> String {
    let u: Vec<u16> = d.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect();
    String::from_utf16_lossy(&u)
}
/// Returns the target's Windows path and the shortcut's arguments.
pub fn target(d: &[u8]) -> Option<(String, String)> {
    if u32le(d, 0)? != 0x4c {
        return None;
    }
    let flags = u32le(d, 0x14)?;
    let mut at = 0x4c;
    let mut path = None;
    if flags & 1 != 0 {
        let n = u16le(d, at)?;
        path = from_id_list(d.get(at + 2..at + 2 + n)?);
        at += 2 + n;
    }
    if flags & 2 != 0 {
        let n = u32le(d, at)?;
        let info = d.get(at..at.checked_add(n)?)?;
        if u32le(info, 8)? & 1 != 0 {
            let head = u32le(info, 4)?;
            let p = if head >= 0x24 { wide(info.get(u32le(info, 0x1c)?..)?) } else { ansi(info.get(u32le(info, 16)?..)?) };
            if p.len() > 3 {
                path = Some(p);
            }
        }
        at += n;
    }
    let mut args = String::new();
    for bit in 2..7 {
        if flags & (1 << bit) == 0 {
            continue;
        }
        let n = u16le(d, at)?;
        let unicode = flags & 0x80 != 0;
        let bytes = n * if unicode { 2 } else { 1 };
        let s = d.get(at + 2..at + 2 + bytes)?;
        if bit == 5 {
            args = if unicode { wide(s) } else { ansi(s) };
        }
        at += 2 + bytes;
    }
    path.map(|p| (p, args))
}
/// Rebuilds a path from shell item ids: a drive item followed by file items.
fn from_id_list(d: &[u8]) -> Option<String> {
    let (mut at, mut out) = (0, String::new());
    while let Some(n) = u16le(d, at).filter(|&n| n >= 3) {
        let item = d.get(at..at + n)?;
        match item[2] & 0x70 {
            0x20 => out = ansi(item.get(3..)?),
            0x30 => {
                let short = ansi(item.get(14..)?);
                // The long name follows in an extension block marked 0xbeef0004.
                let ext = (14..item.len().saturating_sub(4)).find(|&i| item[i..i + 4] == [0x04, 0x00, 0xef, 0xbe]);
                let long = ext.and_then(|i| {
                    let rel = u16le(item, item.len() - 2)?;
                    let block = item.get(rel.max(14)..)?;
                    let name = match u16le(block, 2)? {
                        3 => 20,
                        v if v >= 9 => 46,
                        8 => 42,
                        7 => 38,
                        _ => return None,
                    };
                    let _ = i;
                    Some(wide(block.get(name..)?)).filter(|s| !s.is_empty())
                });
                if !out.ends_with('\\') {
                    out.push('\\');
                }
                out.push_str(&long.unwrap_or(short));
            }
            _ => {}
        }
        at += n;
    }
    (out.len() > 3 && out.as_bytes()[1] == b':').then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn damaged_shortcuts_are_ignored() {
        let mut d = vec![0u8; 0x80];
        d[0] = 0x4c;
        d[0x14] = 0xff;
        for n in 0..d.len() {
            let _ = target(&d[..n]);
        }
        assert_eq!(target(b"hello"), None);
    }
    #[test]
    fn reads_id_list_paths() {
        let mut ids = vec![];
        let drive = [&[0x2fu8][..], b"C:\\\0"].concat();
        ids.extend(((drive.len() + 2) as u16).to_le_bytes());
        ids.extend(&drive);
        let file = [&[0x32u8][..], &[0; 11], b"app.exe\0"].concat();
        ids.extend(((file.len() + 2) as u16).to_le_bytes());
        ids.extend(&file);
        ids.extend([0, 0]);
        assert_eq!(from_id_list(&ids).unwrap(), "C:\\app.exe");
    }
}
