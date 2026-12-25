//! "Modern Window Appearance": light title bars for Windows programs, made only with a few values of
//! the current user's registry. Wine draws title bars from these colours and sizes; no Wine file,
//! theme or other setting is touched.
//!
//! What a value was before is kept next to the prefix, in the exact form in which Wine stored it. The
//! record is written first, so an interruption at any point can be undone. Undoing changes a value only
//! while it is still the one written here; anything a person or program set later stays.
use crate::process;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use winos_core::paths::Paths;
use winos_core::registry::RegFile;
use winos_core::{invalid, IoContext, Result};

const COLORS: &str = "Control Panel\\Colors";
const METRICS: &str = "Control Panel\\Desktop\\WindowMetrics";
const THEME: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\ThemeManager";

struct Value {
    key: &'static str,
    name: &'static str,
    /// What Wine's Light theme stores. Any other value was chosen by someone and is respected.
    stock: &'static str,
    /// `None`: only compared, never written.
    modern: Option<&'static str>,
}
const fn v(key: &'static str, name: &'static str, stock: &'static str, modern: Option<&'static str>) -> Value {
    Value { key, name, stock, modern }
}
/// Values that only make sense together. One custom value keeps its whole group as it is, so a
/// person's own title colour never ends up under a text colour from here.
const GROUPS: [&[Value]; 2] = [
    &[
        v(COLORS, "ActiveTitle", "50 150 250", Some("245 245 245")),
        v(COLORS, "GradientActiveTitle", "50 150 250", Some("245 245 245")),
        v(COLORS, "TitleText", "0 0 0", None),
        v(COLORS, "InactiveTitle", "128 128 128", Some("245 245 245")),
        v(COLORS, "GradientInactiveTitle", "128 128 128", Some("245 245 245")),
        v(COLORS, "InactiveTitleText", "200 200 200", Some("110 110 110")),
    ],
    // Wine draws title buttons `CaptionWidth` wide, but takes the height for the area in which a click
    // means "close". Equal values make every button react where it is drawn.
    &[v(METRICS, "CaptionHeight", "25", None), v(METRICS, "CaptionWidth", "18", Some("25"))],
];

#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Saved {
    key: String,
    name: String,
    /// Exactly as stored, or `None` when the value did not exist.
    old: Option<String>,
    new: String,
    /// The key itself did not exist.
    new_key: bool,
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Record {
    version: u32,
    values: Vec<Saved>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// The registry already was as wanted, or nothing was ever changed.
    Unchanged,
    Applied,
    Restored,
    /// Applied, except for values that somebody had set to something else.
    KeptCustom,
    /// Wine has not loaded its theme here yet and would overwrite the values. Works from the second start.
    Later,
}

fn quoted(s: &str) -> String {
    format!("\"{s}\"")
}
fn record_file(p: &Paths, id: &str) -> PathBuf {
    p.env(id).join("window-look.json")
}
fn read_record(p: &Paths, id: &str) -> Result<Option<Record>> {
    let f = record_file(p, id);
    if !f.is_file() {
        return Ok(None);
    }
    let r: Option<Record> = serde_json::from_slice(&std::fs::read(&f).ctx("Could not read the saved window appearance")?).ok();
    match r {
        // Only values that this module writes may ever be changed because of the record.
        Some(r) if r.version == 1 && r.values.iter().all(|s| GROUPS.iter().flat_map(|g| g.iter()).any(|v| v.key == s.key && v.name == s.name && v.modern.is_some())) => Ok(Some(r)),
        _ => invalid("The saved window appearance is damaged, so nothing was changed"),
    }
}
fn write_record(p: &Paths, id: &str, r: &Record) -> Result<()> {
    const E: &str = "Could not save the current window appearance";
    let (f, tmp) = (record_file(p, id), p.env(id).join("window-look.json.new"));
    let mut o = std::fs::File::create(&tmp).ctx(E)?;
    std::io::Write::write_all(&mut o, &serde_json::to_vec_pretty(r).unwrap_or_default()).ctx(E)?;
    o.sync_all().ctx(E)?;
    std::fs::rename(tmp, f).ctx(E)
}

/// Makes one environment match the setting. Refuses while any Windows program runs, because Wine
/// keeps the registry in memory and writes it back when it ends.
pub fn apply(p: &Paths, id: &str, on: bool) -> Result<Look> {
    let reg = p.prefix(id).join("user.reg");
    let record = read_record(p, id)?;
    if !reg.is_file() {
        return Ok(if on { Look::Later } else { Look::Unchanged });
    }
    if !on && record.is_none() {
        return Ok(Look::Unchanged);
    }
    if !process::list(&p.rootfs()).is_empty() {
        return invalid("Close all Windows programs first");
    }
    let mut u = RegFile::open(&reg)?;
    if on {
        turn_on(p, id, &mut u, record)
    } else {
        turn_off(p, id, &mut u, record.unwrap_or(Record { version: 1, values: vec![] }))
    }
}
fn turn_on(p: &Paths, id: &str, u: &mut RegFile, record: Option<Record>) -> Result<Look> {
    let theme = |n: &str| u.get_str(THEME, n).is_some_and(|v| v.starts_with('1'));
    if !theme("ThemeActive") || !theme("LoadedBefore") {
        return Ok(if record.is_none() && !theme("ThemeActive") { Look::KeptCustom } else { Look::Later });
    }
    let mut r = record.unwrap_or(Record { version: 1, values: vec![] });
    let (known, mut custom, mut changes) = (r.values.len(), false, vec![]);
    for g in GROUPS {
        let is_ours = |v: &Value, now: &Option<String>| {
            let saved = r.values.iter().find(|s| s.key == v.key && s.name == v.name);
            now.is_none() || *now == Some(quoted(v.stock)) || saved.is_some_and(|s| *now == s.old || now.as_deref() == Some(&s.new))
        };
        if !g.iter().all(|v| is_ours(v, &u.raw(v.key, v.name))) {
            custom = true;
            continue;
        }
        for v in g.iter() {
            let Some(new) = v.modern.map(quoted) else { continue };
            let now = u.raw(v.key, v.name);
            if now.as_deref() == Some(&new) {
                continue;
            }
            if !r.values.iter().any(|s| s.key == v.key && s.name == v.name) {
                r.values.push(Saved { key: v.key.into(), name: v.name.into(), old: now, new: new.clone(), new_key: !u.has_key(v.key) });
            }
            changes.push((v, new));
        }
    }
    let kept = if custom { Look::KeptCustom } else { Look::Unchanged };
    if changes.is_empty() {
        return Ok(kept);
    }
    if r.values.len() > known {
        write_record(p, id, &r)?;
    }
    changes.iter().for_each(|(v, new)| u.set_raw(v.key, v.name, new));
    u.save_durable()?;
    Ok(if custom { Look::KeptCustom } else { Look::Applied })
}
fn turn_off(p: &Paths, id: &str, u: &mut RegFile, r: Record) -> Result<Look> {
    let mut changed = false;
    for s in &r.values {
        if u.raw(&s.key, &s.name).as_deref() != Some(&s.new) {
            continue; // Set by someone else since then.
        }
        changed = true;
        match &s.old {
            Some(old) => u.set_raw(&s.key, &s.name, old),
            None => u.remove(&s.key, &s.name),
        }
    }
    r.values.iter().filter(|s| s.new_key).for_each(|s| u.remove_empty_key(&s.key));
    if changed {
        u.save_durable()?;
    }
    // The record goes last: until then, everything can be repeated.
    std::fs::remove_file(record_file(p, id)).ctx("Could not finish restoring the window appearance")?;
    Ok(if changed { Look::Restored } else { Look::Unchanged })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    const REG: &str = "WINE REGISTRY Version 2\n;; All keys relative to \\\\User\\\\S-1-5-21-0-0-0-1000\n\n#arch=win64\n\n[Control Panel\\\\Colors] 1798206768\n#time=1dd947739c95760\n\"ActiveBorder\"=\"255 255 255\"\n\"ActiveTitle\"=\"50 150 250\"\n\"ButtonFace\"=\"245 245 245\"\n\"GradientActiveTitle\"=\"50 150 250\"\n\"GradientInactiveTitle\"=\"128 128 128\"\n\"InactiveTitle\"=\"128 128 128\"\n\"InactiveTitleText\"=\"200 200 200\"\n\"TitleText\"=\"0 0 0\"\n\n[Control Panel\\\\Desktop\\\\WindowMetrics] 1798206768\n#time=1dd947739ca07d2\n\"BorderWidth\"=\"1\"\n\"CaptionFont\"=hex:0a,00,\\\n  00,00\n\"CaptionHeight\"=\"25\"\n\"CaptionWidth\"=\"18\"\n\n[Software\\\\MyApp] 1\n\"Volume\"=dword:00000007\n\"Title\"=\"\\x0928\\x0947\"\n\n[Software\\\\Microsoft\\\\Windows\\\\CurrentVersion\\\\ThemeManager] 1798206768\n\"LoadedBefore\"=\"1\"\n\"ThemeActive\"=\"1\"\n";
    struct Rig(Paths, PathBuf);
    impl Drop for Rig {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.1);
        }
    }
    impl Rig {
        fn new(n: &str, reg: &str) -> Self {
            let d = std::env::temp_dir().join(format!("winos-look-{n}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            let p = Paths::new(&d);
            std::fs::create_dir_all(p.prefix("main")).unwrap();
            std::fs::write(p.prefix("main").join("user.reg"), reg).unwrap();
            Self(p, d)
        }
        fn file(&self) -> PathBuf {
            self.0.prefix("main").join("user.reg")
        }
        fn reg(&self) -> String {
            std::fs::read_to_string(self.file()).unwrap()
        }
        fn edit(&self, from: &str, to: &str) {
            let r = self.reg();
            assert!(r.contains(from), "{from}");
            std::fs::write(self.file(), r.replacen(from, to, 1)).unwrap();
        }
        fn set(&self, on: bool) -> Look {
            apply(&self.0, "main", on).unwrap()
        }
        fn has_record(&self) -> bool {
            record_file(&self.0, "main").exists()
        }
    }
    fn changed_lines(a: &str, b: &str) -> Vec<String> {
        assert_eq!(a.lines().count(), b.lines().count());
        a.lines().zip(b.lines()).filter(|(x, y)| x != y).map(|(_, y)| y.to_string()).collect()
    }

    #[test]
    fn off_never_touches_an_environment() {
        let r = Rig::new("off", REG);
        let time = |f: &Path| f.metadata().unwrap().modified().unwrap();
        let t = time(&r.file());
        assert_eq!(r.set(false), Look::Unchanged);
        assert_eq!((r.reg().as_str(), time(&r.file()), r.has_record()), (REG, t, false));
    }
    #[test]
    fn on_changes_six_values_and_off_restores_every_byte() {
        let r = Rig::new("round", REG);
        for _ in 0..3 {
            assert_eq!(r.set(true), Look::Applied);
            assert_eq!(
                changed_lines(REG, &r.reg()),
                [
                    "\"ActiveTitle\"=\"245 245 245\"",
                    "\"GradientActiveTitle\"=\"245 245 245\"",
                    "\"GradientInactiveTitle\"=\"245 245 245\"",
                    "\"InactiveTitle\"=\"245 245 245\"",
                    "\"InactiveTitleText\"=\"110 110 110\"",
                    "\"CaptionWidth\"=\"25\""
                ]
            );
            assert_eq!(r.set(true), Look::Unchanged, "a second time changes nothing");
            assert_eq!(r.set(false), Look::Restored);
            assert_eq!((r.reg().as_str(), r.has_record()), (REG, false));
        }
    }
    #[test]
    fn values_and_keys_that_did_not_exist_are_removed_again() {
        // One value is missing, and so is the whole key with the sizes.
        let a = REG.find("[Control Panel\\\\Desktop").unwrap();
        let b = REG.find("[Software\\\\MyApp]").unwrap();
        let reg = format!("{}{}", &REG[..a], &REG[b..]).replace("\"InactiveTitle\"=\"128 128 128\"\n", "");
        let r = Rig::new("absent", &reg);
        assert_eq!(r.set(true), Look::Applied);
        assert!(r.reg().contains("\"InactiveTitle\"=\"245 245 245\"") && r.reg().contains("\"CaptionWidth\"=\"25\""));
        assert_eq!(r.set(false), Look::Restored);
        assert_eq!(r.reg(), reg);
    }
    #[test]
    fn custom_colours_and_sizes_are_kept() {
        let r = Rig::new("custom", &REG.replace("\"TitleText\"=\"0 0 0\"", "\"TitleText\"=\"255 255 0\""));
        let before = r.reg();
        assert_eq!(r.set(true), Look::KeptCustom);
        assert_eq!(changed_lines(&before, &r.reg()), ["\"CaptionWidth\"=\"25\""], "no colour is changed when one is custom");
        r.set(false);
        assert_eq!(r.reg(), before);
        let r = Rig::new("custom2", &REG.replace("\"CaptionHeight\"=\"25\"", "\"CaptionHeight\"=\"40\""));
        assert_eq!(r.set(true), Look::KeptCustom);
        assert!(r.reg().contains("\"CaptionWidth\"=\"18\"") && r.reg().contains("\"ActiveTitle\"=\"245 245 245\""));
    }
    #[test]
    fn changes_made_while_on_survive_turning_off() {
        let r = Rig::new("later", REG);
        r.set(true);
        r.edit("\"ActiveTitle\"=\"245 245 245\"", "\"ActiveTitle\"=\"200 0 0\"");
        r.edit("\"Volume\"=dword:00000007", "\"Volume\"=dword:00000009");
        assert_eq!(r.set(true), Look::KeptCustom, "a newer colour is not overwritten");
        assert!(r.reg().contains("\"ActiveTitle\"=\"200 0 0\""));
        assert_eq!(r.set(false), Look::Restored);
        assert_eq!(changed_lines(REG, &r.reg()), ["\"ActiveTitle\"=\"200 0 0\"", "\"Volume\"=dword:00000009"]);
        assert!(!r.has_record());
    }
    #[test]
    fn an_interruption_can_always_be_undone() {
        // Record written, registry not yet.
        let r = Rig::new("crash", REG);
        r.set(true);
        let modern = r.reg();
        std::fs::write(r.file(), REG).unwrap();
        assert_eq!(r.set(false), Look::Unchanged);
        assert_eq!((r.reg().as_str(), r.has_record()), (REG, false));
        // The same, then turned on again.
        r.set(true);
        std::fs::write(r.file(), REG).unwrap();
        assert_eq!(r.set(true), Look::Applied);
        assert_eq!(r.reg(), modern);
        // Registry restored, record not yet deleted.
        let rec = std::fs::read(record_file(&r.0, "main")).unwrap();
        r.set(false);
        std::fs::write(record_file(&r.0, "main"), rec).unwrap();
        r.set(false);
        assert_eq!((r.reg().as_str(), r.has_record()), (REG, false));
    }
    #[test]
    fn a_new_prefix_waits_for_the_first_start() {
        let r = Rig::new("new", &REG.replace("\"LoadedBefore\"=\"1\"\n", ""));
        let before = r.reg();
        assert_eq!(r.set(true), Look::Later);
        assert_eq!((r.reg(), r.has_record()), (before, false));
        let r = Rig::new("notheme", &REG.replace("\"ThemeActive\"=\"1\"", "\"ThemeActive\"=\"0\""));
        assert_eq!(r.set(true), Look::KeptCustom);
        assert!(!r.has_record());
    }
    #[test]
    fn a_damaged_or_foreign_record_changes_nothing() {
        let r = Rig::new("damaged", REG);
        for bad in ["{", r#"{"version":1,"values":[{"key":"Software\\MyApp","name":"Volume","old":null,"new":"dword:00000007","new_key":false}]}"#, r#"{"version":9,"values":[]}"#]
        {
            std::fs::write(record_file(&r.0, "main"), bad).unwrap();
            assert!(apply(&r.0, "main", false).is_err() && apply(&r.0, "main", true).is_err());
            assert_eq!(r.reg(), REG);
        }
    }
    #[test]
    fn refuses_while_a_windows_program_runs() {
        use std::os::unix::process::CommandExt;
        let r = Rig::new("busy", REG);
        // A process counts as a Windows program when it was started from the runtime.
        let box64 = r.0.rootfs().join("usr/local/bin/box64");
        let mut c = std::process::Command::new("sleep").arg0(&box64).arg("30").spawn().unwrap();
        while process::list(&r.0.rootfs()).is_empty() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let e = apply(&r.0, "main", true).unwrap_err().to_string();
        assert!(e.contains("Close all Windows programs"), "{e}");
        assert_eq!((r.reg().as_str(), r.has_record()), (REG, false));
        c.kill().unwrap();
        c.wait().unwrap();
        assert_eq!(r.set(true), Look::Applied);
    }
}
