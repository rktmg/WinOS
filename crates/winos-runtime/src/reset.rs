//! Gives an environment fresh Windows files. The old one stays complete until the new one is ready.
//!
//! Order: build the new environment beside the old one (can be cancelled), swap the two folders, move
//! what is kept, update the library, delete the rest. After the swap every step can be repeated, and
//! [`recover`] does so when WinOS starts, so an interruption never loses a file.
use crate::environment;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use winos_core::assets::Assets;
use winos_core::model::valid_id;
use winos_core::paths::Paths;
use winos_core::{invalid, IoContext, Result};

/// In a new environment whose reset is not finished. Its text says what happens to personal files.
pub const MARK: &str = "winos-reset";
/// In a restored environment that is not in the library yet.
pub const RESTORING: &str = "winos-restoring";
const KEEP: &str = "keep";
/// Folders on drive C: that belong to Windows and to installed programs.
const SYSTEM: [&str; 4] = ["windows", "program files", "program files (x86)", "programdata"];
/// What a new environment has in its program folders.
const STOCK: [&str; 5] = ["common files", "internet explorer", "windows media player", "windows nt", "microsoft"];
const START_MENU: &str = "AppData/Roaming/Microsoft/Windows/Start Menu";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    /// Windows path.
    pub name: String,
    pub files: u64,
    pub bytes: u64,
}
/// What a reset would do, for the question before it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// Installed programs and their shared data. Deleted by both kinds of reset.
    pub programs: Vec<Part>,
    /// Everything else on drive C:, such as documents, saved games and program settings.
    pub personal: Vec<Part>,
}

fn lower(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().to_lowercase()
}
fn children(d: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect();
    v.sort();
    v
}
fn is_dir(p: &Path) -> bool {
    p.symlink_metadata().is_ok_and(|m| m.is_dir())
}
fn measure(p: &Path) -> (u64, u64) {
    match p.symlink_metadata() {
        Ok(m) if m.is_dir() => children(p).iter().map(|c| measure(c)).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1)),
        Ok(m) => (1, m.len()),
        Err(_) => (0, 0),
    }
}
/// Lists what is on drive C:. May take a moment for large environments.
pub fn plan(p: &Paths, id: &str) -> Plan {
    let c = p.prefix(id).join("drive_c");
    let part = |f: &Path| {
        let (files, bytes) = measure(f);
        Part { name: format!("C:\\{}", f.strip_prefix(&c).unwrap_or(f).to_string_lossy().replace('/', "\\")), files, bytes }
    };
    let mut plan = Plan::default();
    for top in children(&c) {
        let n = lower(&top);
        if n == "windows" {
            continue;
        } else if SYSTEM.contains(&n.as_str()) {
            plan.programs.extend(children(&top).iter().filter(|f| !STOCK.contains(&lower(f).as_str())).map(|f| part(f)));
        } else if n == "users" {
            for user in children(&top) {
                if is_dir(&user) {
                    plan.personal.extend(children(&user).iter().map(|f| part(f)));
                } else {
                    plan.personal.push(part(&user));
                }
            }
        } else {
            plan.personal.push(part(&top));
        }
    }
    plan.personal.retain(|x| x.files > 0);
    plan
}

/// Whether a program with this Windows path goes out of the library with a reset.
pub fn leaves_library(path: &str, keep: bool) -> bool {
    let p = path.to_lowercase();
    p.strip_prefix("c:\\").is_some_and(|rest| !keep || SYSTEM.contains(&rest.split('\\').next().unwrap_or("")))
}

/// Puts a folder out of use at once and then deletes it. What cannot be deleted now goes at the next start.
pub fn discard(p: &Paths, dir: &Path) -> Result<()> {
    if dir.symlink_metadata().is_err() {
        return Ok(());
    }
    let to = (0..).map(|i| p.envs().join(format!(".trash-{i}"))).find(|t| t.symlink_metadata().is_err()).unwrap();
    std::fs::rename(dir, &to).ctx("Could not remove old files")?;
    let _ = std::fs::remove_dir_all(to);
    Ok(())
}
/// Moves `from` over `to`. The files of the user win over those of a new environment.
fn merge(from: &Path, to: &Path) -> Result<()> {
    const E: &str = "Could not move your files. They are safe, and WinOS tries again when it starts";
    if is_dir(from) && is_dir(to) {
        for e in std::fs::read_dir(from).ctx(E)? {
            let n = e.ctx(E)?.file_name();
            merge(&from.join(&n), &to.join(&n))?;
        }
        return Ok(());
    }
    if is_dir(to) {
        std::fs::remove_dir_all(to).ctx(E)?;
    }
    if is_dir(from) && to.symlink_metadata().is_ok() {
        std::fs::remove_file(to).ctx(E)?;
    }
    std::fs::rename(from, to).ctx(E)
}
fn old_dir(p: &Paths, id: &str) -> PathBuf {
    p.envs().join(format!(".old-{id}"))
}
/// Moves kept files after the swap. Returns whether they were kept, or `None` without an unfinished reset.
fn move_kept(p: &Paths, id: &str) -> Result<Option<bool>> {
    let Ok(what) = std::fs::read_to_string(p.env(id).join(MARK)) else { return Ok(None) };
    let old = old_dir(p, id).join("prefix/drive_c");
    let keep = what == KEEP;
    if keep && is_dir(&old) {
        // Shortcuts to programs that are gone.
        for user in children(&old.join("users")) {
            discard(p, &user.join(START_MENU))?;
        }
        for f in children(&old) {
            if !SYSTEM.contains(&lower(&f).as_str()) {
                merge(&f, &p.prefix(id).join("drive_c").join(f.file_name().unwrap()))?;
            }
        }
    }
    Ok(Some(keep))
}
/// Whether a reset was swapped in but could not be completed. The next start of WinOS completes it.
pub fn unfinished(p: &Paths, id: &str) -> bool {
    p.env(id).join(MARK).exists() || old_dir(p, id).exists()
}
/// Called once the library is saved: nothing refers to the old environment any more.
pub fn settle(p: &Paths, id: &str) -> Result<()> {
    discard(p, &old_dir(p, id))?;
    std::fs::remove_file(p.env(id).join(MARK)).ctx("Could not finish the reset")
}
/// Builds and swaps. `commit` is asked once, right before the first change to the old environment; it
/// fails when the user cancelled. The caller updates the library and then calls [`settle`].
pub fn run(p: &Paths, a: &Assets, id: &str, keep: bool, cancel: &AtomicBool, commit: &dyn Fn() -> Result<()>) -> Result<()> {
    let (env, old, new) = (p.env(id), old_dir(p, id), p.envs().join(format!(".new-{id}")));
    if unfinished(p, id) {
        return invalid("The last reset is not finished. Close WinOS completely and open it again");
    }
    let r = environment::build(p, a, &new, cancel).and_then(|_| {
        std::fs::write(new.join(MARK), if keep { KEEP } else { "erase" }).ctx("Could not prepare the reset")?;
        // SAFETY: no arguments. The new files must be on the disk before the old ones go.
        unsafe { libc::sync() };
        commit()
    });
    if let Err(e) = r {
        let _ = discard(p, &new);
        return Err(e);
    }
    let had = env.exists();
    if had {
        if let Err(e) = std::fs::rename(&env, &old).ctx("Could not replace the environment") {
            let _ = discard(p, &new);
            return Err(e);
        }
    }
    if let Err(e) = std::fs::rename(&new, &env).ctx("Could not replace the environment") {
        if had {
            let _ = std::fs::rename(&old, &env);
        }
        let _ = discard(p, &new);
        return Err(e);
    }
    move_kept(p, id).map(|_| ())
}
/// Repairs what an interruption left behind. Quick; deleting is left to [`empty_trash`].
/// Returns the environments whose reset is now complete except for the library, with `keep`.
pub fn recover(p: &Paths, known: &[String]) -> (Vec<(String, bool)>, Vec<String>) {
    let (mut done, mut problems) = (vec![], vec![]);
    for f in children(&p.envs()) {
        let n = f.file_name().unwrap().to_string_lossy().into_owned();
        if let Some(id) = n.strip_prefix(".old-").filter(|i| valid_id(i)) {
            if !p.env(id).exists() {
                // Stopped between the two renames: the old environment is complete.
                if let Err(e) = std::fs::rename(&f, p.env(id)) {
                    problems.push(format!("Could not bring back environment {id}: {e}"));
                }
            }
        }
    }
    let trash = |f: &Path| {
        let to = (0..).map(|i| p.envs().join(format!(".trash-{i}"))).find(|t| t.symlink_metadata().is_err()).unwrap();
        let _ = std::fs::rename(f, to);
    };
    for f in children(&p.envs()) {
        let n = f.file_name().unwrap().to_string_lossy().into_owned();
        if n.starts_with(".new-") || n == ".restore" || n == ".incoming" {
            trash(&f);
        } else if valid_id(&n) && f.join(RESTORING).exists() {
            if known.contains(&n) {
                let _ = std::fs::remove_file(f.join(RESTORING));
            } else {
                trash(&f); // An unfinished copy of a backup that still exists.
            }
        } else if valid_id(&n) {
            match move_kept(p, &n) {
                Ok(Some(keep)) => done.push((n, keep)),
                Ok(None) => {}
                Err(e) => problems.push(e.to_string()),
            }
        }
    }
    for f in children(&p.backups()) {
        if f.extension().is_some_and(|e| e == "part") {
            let _ = std::fs::remove_file(f);
        }
    }
    (done, problems)
}
pub fn empty_trash(p: &Paths) {
    for f in children(&p.envs()) {
        if lower(&f).starts_with(".trash-") {
            let _ = if is_dir(&f) { std::fs::remove_dir_all(f) } else { std::fs::remove_file(f) };
        }
    }
}
