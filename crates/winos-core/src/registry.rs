//! Edits Wine's text registry files (`system.reg`, `user.reg`) while Wine is not running.
use crate::{invalid, IoContext, Result};
use std::path::{Path, PathBuf};

pub struct RegFile {
    path: PathBuf,
    lines: Vec<String>,
}

fn escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '"' => o.push_str("\\\""),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            // Wine reads \x followed by four hex digits as UTF-16 code units.
            c if (c as u32) < 32 || (c as u32) > 126 => {
                let mut b = [0; 2];
                c.encode_utf16(&mut b).iter().for_each(|u| o.push_str(&format!("\\x{u:04x}")));
            }
            c => o.push(c),
        }
    }
    o
}
fn unescape(s: &str) -> String {
    let mut units: Vec<u16> = vec![];
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        let mut push = |c: char| units.extend(c.encode_utf16(&mut [0; 2]).iter());
        if c != '\\' {
            push(c);
            continue;
        }
        match it.next() {
            Some('n') => push('\n'),
            Some('r') => push('\r'),
            Some('t') => push('\t'),
            Some('x') => {
                let mut v = 0u16;
                for _ in 0..4 {
                    match it.peek().and_then(|c| c.to_digit(16)) {
                        Some(d) => {
                            v = v << 4 | d as u16;
                            it.next();
                        }
                        None => break,
                    }
                }
                units.push(v);
            }
            Some(c) => push(c),
            None => {}
        }
    }
    String::from_utf16_lossy(&units)
}

impl RegFile {
    pub fn open(path: &Path) -> Result<Self> {
        let text = std::fs::read(path).ctx("Could not open the Windows registry")?;
        let text = String::from_utf8_lossy(&text);
        if !text.starts_with("WINE REGISTRY Version 2") {
            return invalid("The Windows registry file is damaged");
        }
        Ok(Self { path: path.into(), lines: text.lines().map(str::to_string).collect() })
    }
    pub fn save(&self) -> Result<()> {
        let tmp = self.path.with_extension("reg.new");
        std::fs::write(&tmp, self.lines.join("\n") + "\n").ctx("Could not write the registry")?;
        std::fs::rename(&tmp, &self.path).ctx("Could not write the registry")
    }
    /// Like [`Self::save`], but the data is on the disk before the old file is replaced.
    pub fn save_durable(&self) -> Result<()> {
        const E: &str = "Could not write the registry";
        let tmp = self.path.with_extension("reg.new");
        let mut f = std::fs::File::create(&tmp).ctx(E)?;
        std::io::Write::write_all(&mut f, (self.lines.join("\n") + "\n").as_bytes()).ctx(E)?;
        f.sync_all().ctx(E)?;
        std::fs::rename(&tmp, &self.path).ctx(E)
    }
    fn header(key: &str) -> String {
        format!("[{}]", escape(key))
    }
    /// Line range of a key's body, without its header.
    fn section(&self, key: &str) -> Option<(usize, usize)> {
        let h = Self::header(key).to_lowercase();
        let i = self.lines.iter().position(|l| l.to_lowercase().starts_with(&h))?;
        let end = self.lines[i + 1..].iter().position(|l| l.starts_with('[')).map_or(self.lines.len(), |n| i + 1 + n);
        Some((i + 1, end))
    }
    fn value_prefix(name: &str) -> String {
        if name.is_empty() {
            "@=".into()
        } else {
            format!("\"{}\"=", escape(name))
        }
    }
    fn find(&self, key: &str, name: &str) -> Option<usize> {
        let (a, b) = self.section(key)?;
        let p = Self::value_prefix(name).to_lowercase();
        (a..b).find(|&i| self.lines[i].to_lowercase().starts_with(&p))
    }
    /// Lines used by the value at `i`; hex data may continue after a trailing backslash.
    fn span(&self, i: usize) -> usize {
        1 + self.lines[i..].iter().take_while(|l| l.ends_with('\\') && !l.ends_with("\\\\")).count()
    }
    fn put(&mut self, key: &str, name: &str, value: String) {
        let line = Self::value_prefix(name) + &value;
        if let Some(i) = self.find(key, name) {
            let n = self.span(i);
            self.lines.splice(i..(i + n).min(self.lines.len()), [line]);
        } else if let Some((a, b)) = self.section(key) {
            let at = (a..b).rev().find(|&i| !self.lines[i].is_empty()).map_or(a, |i| i + 1);
            self.lines.insert(at, line);
        } else {
            self.lines.extend([String::new(), format!("{} {}", Self::header(key), crate::model::now()), line]);
        }
    }
    pub fn set_str(&mut self, key: &str, name: &str, v: &str) {
        self.put(key, name, format!("\"{}\"", escape(v)));
    }
    pub fn set_dword(&mut self, key: &str, name: &str, v: u32) {
        self.put(key, name, format!("dword:{v:08x}"));
    }
    pub fn get_str(&self, key: &str, name: &str) -> Option<String> {
        let l = &self.lines[self.find(key, name)?];
        let v = &l[Self::value_prefix(name).len()..];
        let v = v.strip_prefix("str(2):").unwrap_or(v);
        Some(unescape(v.strip_prefix('"')?.strip_suffix('"')?))
    }
    pub fn get_dword(&self, key: &str, name: &str) -> Option<u32> {
        let l = &self.lines[self.find(key, name)?];
        u32::from_str_radix(l[Self::value_prefix(name).len()..].strip_prefix("dword:")?, 16).ok()
    }
    /// A value exactly as it is stored, with its type. Long data keeps its line breaks.
    pub fn raw(&self, key: &str, name: &str) -> Option<String> {
        let i = self.find(key, name)?;
        let all = self.lines[i..(i + self.span(i)).min(self.lines.len())].join("\n");
        Some(all[Self::value_prefix(name).len()..].to_string())
    }
    /// Stores what [`Self::raw`] returned.
    pub fn set_raw(&mut self, key: &str, name: &str, v: &str) {
        self.put(key, name, v.into());
    }
    pub fn has_key(&self, key: &str) -> bool {
        self.section(key).is_some()
    }
    /// Removes a key that holds no values and no other keys.
    pub fn remove_empty_key(&mut self, key: &str) {
        let Some((a, b)) = self.section(key) else { return };
        if self.subkeys(key).is_empty() && self.lines[a..b].iter().all(|l| l.is_empty() || l.starts_with('#')) {
            // The blank line before the header belongs to it.
            let from = if a >= 2 && self.lines[a - 2].is_empty() { a - 2 } else { a - 1 };
            self.lines.drain(from..b);
        }
    }
    pub fn remove(&mut self, key: &str, name: &str) {
        if let Some(i) = self.find(key, name) {
            let n = self.span(i);
            self.lines.drain(i..(i + n).min(self.lines.len()));
        }
    }
    /// Direct child keys of `key`.
    pub fn subkeys(&self, key: &str) -> Vec<String> {
        let p = format!("[{}\\\\", escape(key)).to_lowercase();
        self.lines
            .iter()
            .filter(|l| l.to_lowercase().starts_with(&p))
            .filter_map(|l| {
                let rest = &l[p.len()..l.rfind(']')?];
                (!rest.contains("\\\\")).then(|| unescape(rest))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SAMPLE: &str = "WINE REGISTRY Version 2\n;; All keys relative to \\\\User\\\\S-1-5-21-0-0-0-1000\n\n#arch=win64\n\n[Software\\\\Wine\\\\Fonts] 1758569987\n#time=1dc2c0\n\"Codepages\"=\"1252,437\"\n\"Blob\"=hex:01,02,\\\n  03,04\n\"After\"=dword:0000000a\n\n[Software\\\\Wine\\\\Fonts\\\\Sub] 1\n@=\"x\"\n";
    fn file(n: &str) -> RegFile {
        let p = std::env::temp_dir().join(format!("winos-reg-{n}-{}.reg", std::process::id()));
        std::fs::write(&p, SAMPLE).unwrap();
        RegFile::open(&p).unwrap()
    }
    #[test]
    fn round_trip_keeps_untouched_lines() {
        let f = file("rt");
        f.save().unwrap();
        assert_eq!(std::fs::read_to_string(&f.path).unwrap(), SAMPLE);
        std::fs::remove_file(&f.path).unwrap();
    }
    #[test]
    fn edits_existing_new_and_multiline_values() {
        let mut f = file("edit");
        std::fs::remove_file(&f.path).unwrap();
        f.set_str("software\\wine\\fonts", "codepages", "932,932");
        assert_eq!(f.get_str("Software\\Wine\\Fonts", "Codepages").unwrap(), "932,932");
        f.set_dword("Software\\Wine\\Fonts", "Blob", 5);
        assert_eq!(f.get_dword("Software\\Wine\\Fonts", "Blob"), Some(5));
        assert_eq!(f.get_dword("Software\\Wine\\Fonts", "After"), Some(10));
        assert!(!f.lines.iter().any(|l| l.contains("03,04")), "continuation line removed");
        f.set_str("New\\Key", "", "C:\\नेपाल \"q\"");
        assert_eq!(f.get_str("New\\Key", "").unwrap(), "C:\\नेपाल \"q\"");
        f.remove("New\\Key", "");
        assert_eq!(f.get_str("New\\Key", ""), None);
        assert_eq!(f.subkeys("Software\\Wine\\Fonts"), ["Sub"]);
    }
    #[test]
    fn raw_values_and_new_keys_leave_no_trace() {
        let mut f = file("raw");
        std::fs::remove_file(&f.path).unwrap();
        let before = f.lines.clone();
        let k = "Software\\Wine\\Fonts";
        let blob = f.raw(k, "Blob").unwrap();
        assert_eq!(blob, "hex:01,02,\\\n  03,04");
        assert_eq!(f.raw(k, "Nothing"), None);
        f.set_str(k, "Blob", "x");
        f.set_raw(k, "Blob", &blob);
        assert_eq!(f.lines.join("\n"), before.join("\n"));
        f.set_str("Control Panel\\New", "A", "1");
        assert!(f.has_key("control panel\\new"));
        f.remove_empty_key("Control Panel\\New");
        assert!(f.has_key("Control Panel\\New"), "a key with values stays");
        f.remove("Control Panel\\New", "A");
        f.remove_empty_key("Control Panel\\New");
        f.remove_empty_key(k);
        assert_eq!(f.lines.join("\n"), before.join("\n"));
    }
}
