//! Windows environments (Wine prefixes): creation, configuration, drives, backup.
use crate::install::{apply_component, copy_common_dlls, restore_builtin};
use crate::probe::Graphics;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use winos_core::archive::{extract_tzst, Options};
use winos_core::assets::Assets;
use winos_core::model::*;
use winos_core::paths::{is_inside, Paths};
use winos_core::registry::RegFile;
use winos_core::{invalid, IoContext, Result};

const D3D: [&str; 9] = ["d3d8.dll", "d3d9.dll", "d3d10.dll", "d3d10_1.dll", "d3d10core.dll", "d3d11.dll", "d3d12.dll", "d3d12core.dll", "dxgi.dll"];
const OVERRIDES: &str = "Software\\Wine\\DllOverrides";
/// Fonts that Windows programs expect, with freely licensed look-alikes shipped by WinOS.
const FONTS: [(&str, &str); 6] = [
    ("Arial", "Liberation Sans"),
    ("Times New Roman", "Liberation Serif"),
    ("Courier New", "Liberation Mono"),
    ("Segoe UI", "Liberation Sans"),
    ("MS Shell Dlg 2", "Tahoma"),
    ("Helvetica", "Liberation Sans"),
];

/// System colours that go with the light theme.
const COLORS: [(&str, &str); 14] = [
    ("ActiveTitle", "245 245 245"),
    ("GradientActiveTitle", "245 245 245"),
    ("TitleText", "0 0 0"),
    ("InactiveTitle", "255 255 255"),
    ("GradientInactiveTitle", "255 255 255"),
    ("InactiveTitleText", "132 132 132"),
    ("ButtonFace", "245 245 245"),
    ("Menu", "245 245 245"),
    ("MenuBar", "245 245 245"),
    ("Hilight", "0 95 184"),
    ("MenuHilight", "0 95 184"),
    ("ActiveBorder", "245 245 245"),
    ("InactiveBorder", "255 255 255"),
    ("AppWorkSpace", "171 171 171"),
];

pub fn create(p: &Paths, a: &Assets, id: &str) -> Result<()> {
    create_or_stop(p, a, id, &AtomicBool::new(false), &|| Ok(()))
}
/// `commit` is called right before the environment gets its name. It fails when the task was cancelled.
pub fn create_or_stop(p: &Paths, a: &Assets, id: &str, cancel: &AtomicBool, commit: &dyn Fn() -> Result<()>) -> Result<()> {
    if !valid_id(id) {
        return invalid("Invalid environment name");
    }
    let dir = p.env(id);
    if p.prefix(id).join("system.reg").is_file() {
        return Ok(());
    }
    // Built under a temporary name: a half-finished environment is never used.
    let tmp = p.envs().join(format!(".new-{id}"));
    let r = build(p, a, &tmp, cancel).and_then(|_| {
        commit()?;
        // Reached only when no usable prefix exists there.
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::rename(&tmp, &dir).ctx("Could not create the environment")
    });
    if r.is_err() {
        let _ = std::fs::remove_dir_all(&tmp);
    }
    r
}
/// Writes a fresh environment to the folder `tmp`.
pub fn build(p: &Paths, a: &Assets, tmp: &Path, cancel: &AtomicBool) -> Result<()> {
    let _ = std::fs::remove_dir_all(tmp);
    let (r, _) = a.open("runtime/prefix.tzst")?;
    extract_tzst(r, tmp, &Options { relocate: true, filter: None }, cancel, &mut |_| {})?;
    std::fs::rename(tmp.join(".wine"), tmp.join("prefix")).ctx("Could not create the environment")?;
    let windows = tmp.join("prefix/drive_c/windows");
    copy_common_dlls(p, a, &windows)?;
    extract_tzst(a.open("runtime/fonts.tzst")?.0, &windows.join("Fonts"), &Options::default(), cancel, &mut |_| {})?;
    for d in ["home/.cache", "home/.config"] {
        std::fs::create_dir_all(tmp.join(d)).ctx("Could not create the environment")?;
    }
    let mut u = RegFile::open(&tmp.join("prefix/user.reg"))?;
    u.set_str("Software\\Wine\\Drivers", "Graphics", "x11");
    u.set_str("Software\\Wine\\Drivers", "Audio", "alsa");
    // Wine's own flat "Light" theme instead of the classic grey look.
    const THEME: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\ThemeManager";
    for (n, v) in [("ThemeActive", "1"), ("ColorName", "Blue"), ("SizeName", "NormalSize"), ("DllName", "C:\\windows\\resources\\themes\\light\\light.msstyles")] {
        u.set_str(THEME, n, v);
    }
    for (n, v) in COLORS {
        u.set_str("Control Panel\\Colors", n, v);
    }
    for (from, to) in FONTS {
        u.set_str("Software\\Wine\\Fonts\\Replacements", from, to);
    }
    u.save()
}
/// Deletes an environment and everything installed in it. Callers confirm with the user first.
pub fn delete(p: &Paths, id: &str) -> Result<()> {
    let dir = p.env(id);
    if !valid_id(id) || !is_inside(&p.envs(), &dir) {
        return invalid("Environment not found");
    }
    std::fs::remove_dir_all(dir).ctx("Could not delete the environment")
}

/// Drive letters: C: the prefix, D: imported files, E: phone storage when readable, Z: the runtime.
pub fn link_drives(p: &Paths, id: &str, phone: Option<&Path>) -> Result<()> {
    let d = p.prefix(id).join("dosdevices");
    std::fs::create_dir_all(&d).ctx("Could not set up drives")?;
    for e in std::fs::read_dir(&d).ctx("Could not set up drives")?.flatten() {
        let n = e.file_name();
        let n = n.to_string_lossy();
        if n.len() == 2 && n.ends_with(':') {
            // Removes the link or placeholder itself, never its target.
            let _ = std::fs::remove_file(e.path());
        }
    }
    std::fs::create_dir_all(p.shared()).ctx("Could not set up drives")?;
    let mut links = vec![("c:", PathBuf::from("../drive_c")), ("d:", p.shared()), ("z:", p.rootfs())];
    links.extend(phone.map(|x| ("e:", x.to_path_buf())));
    for (n, to) in links {
        symlink(to, d.join(n)).ctx("Could not set up drives")?;
    }
    Ok(())
}

/// Converts `C:\...` and `D:\...` to a host path, refusing to leave the drive.
pub fn host_path(p: &Paths, id: &str, win: &str) -> Option<PathBuf> {
    let b = win.as_bytes();
    if b.len() < 3 || b[1] != b':' {
        return None;
    }
    let base = match b[0].to_ascii_lowercase() {
        b'c' => p.prefix(id).join("drive_c"),
        b'd' => p.shared(),
        _ => return None,
    };
    let mut out = base;
    for part in win[2..].split('\\').filter(|s| !s.is_empty() && *s != ".") {
        if part == ".." || part.contains('/') {
            return None;
        }
        let exact = out.join(part);
        // Windows paths ignore case; the host filesystem does not.
        out = if exact.symlink_metadata().is_ok() {
            exact
        } else {
            let hit = std::fs::read_dir(&out).ok().and_then(|r| r.flatten().find(|e| e.file_name().to_string_lossy().to_lowercase() == part.to_lowercase()));
            hit.map_or(exact, |e| e.path())
        };
    }
    Some(out)
}
pub fn windows_path(p: &Paths, id: &str, host: &Path) -> Option<String> {
    for (l, base) in [("C:", p.prefix(id).join("drive_c")), ("D:", p.shared())] {
        if let Ok(r) = host.strip_prefix(&base) {
            return Some(format!("{l}\\{}", r.to_string_lossy().replace('/', "\\")));
        }
    }
    None
}

/// What `DirectX::Auto` means on this device.
pub fn resolve_directx(d: DirectX, graphics: Graphics) -> DirectX {
    match (d, graphics) {
        (DirectX::Gdi, _) => DirectX::Gdi,
        // Without a usable Vulkan driver, Direct3D goes through OpenGL drawn by the processor.
        (_, Graphics::Software) => DirectX::WineGl,
        (DirectX::Auto, Graphics::Turnip) => DirectX::Dxvk2,
        // Phone makers' drivers rarely have what DXVK 2 needs; 1.10 asks for much less.
        (DirectX::Auto, Graphics::Bridge) => DirectX::Dxvk1,
        (d, _) => d,
    }
}
/// Installs the matching Direct3D DLLs. Returns the marker to store when something changed.
pub fn apply_directx(p: &Paths, a: &Assets, env: &Environment, d: DirectX) -> Result<Option<String>> {
    let want = format!("{d:?}-{}", crate::install::RUNTIME_VERSION);
    if env.directx_installed == want {
        return Ok(None);
    }
    let win = p.prefix(&env.id).join("drive_c/windows");
    restore_builtin(p, &win, &D3D)?;
    match d {
        DirectX::Dxvk2 | DirectX::Auto => {
            apply_component(p, a, "dxvk", "2.4.1", &win)?;
            apply_component(p, a, "vkd3d", "2.14.1", &win)?;
        }
        DirectX::Dxvk1 => {
            apply_component(p, a, "dxvk", "1.10.3", &win)?;
            apply_component(p, a, "vkd3d", "2.14.1", &win)?;
        }
        DirectX::WineD3D | DirectX::WineGl | DirectX::Gdi => {}
    }
    Ok(Some(want))
}
/// Writes DLL load order for the coming run.
pub fn apply_registry(p: &Paths, id: &str, c: &RunConfig, d: DirectX) -> Result<()> {
    let mut u = RegFile::open(&p.prefix(id).join("user.reg"))?;
    let native = matches!(d, DirectX::Dxvk1 | DirectX::Dxvk2);
    for n in D3D {
        let n = n.trim_end_matches(".dll");
        u.set_str(OVERRIDES, n, if native { "native,builtin" } else { "builtin" });
    }
    u.set_str("Software\\Wine\\Drivers", "Audio", if c.audio { "alsa" } else { "" });
    // Overrides set by an earlier run are tracked, so removing one in the app removes it here.
    let old = u.get_str("Software\\WinOS", "Overrides").unwrap_or_default();
    for n in old.split(',').filter(|n| !n.is_empty() && !c.dll_overrides.contains_key(*n)) {
        u.remove(OVERRIDES, n);
    }
    for (n, v) in &c.dll_overrides {
        u.set_str(OVERRIDES, n, if v == "disabled" { "" } else { v });
    }
    u.set_str("Software\\WinOS", "Overrides", &c.dll_overrides.keys().cloned().collect::<Vec<_>>().join(","));
    u.save()
}

/// Programs an environment offers through its Start menu and desktop.
pub fn shortcuts(p: &Paths, id: &str) -> Vec<(String, String, String)> {
    fn walk(d: &Path, depth: u8, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let path = e.path();
            if e.file_type().is_ok_and(|t| t.is_dir()) && depth < 6 {
                walk(&path, depth + 1, out);
            } else if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) {
                out.push(path);
            }
        }
    }
    let c = p.prefix(id).join("drive_c");
    let mut files = vec![];
    walk(&c.join("ProgramData/Microsoft/Windows/Start Menu"), 0, &mut files);
    for u in std::fs::read_dir(c.join("users")).into_iter().flatten().flatten() {
        walk(&u.path().join("Desktop"), 0, &mut files);
        walk(&u.path().join("AppData/Roaming/Microsoft/Windows/Start Menu"), 0, &mut files);
    }
    let mut out: Vec<(String, String, String)> = vec![];
    for f in files {
        let Some((target, args)) = std::fs::read(&f).ok().and_then(|d| crate::lnk::target(&d)) else { continue };
        let name = f.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let low = target.to_lowercase();
        let skip = !low.ends_with(".exe") || low.starts_with("c:\\windows\\") || low.contains("unins") || name.to_lowercase().starts_with("uninstall");
        if !skip && !out.iter().any(|o| o.1.eq_ignore_ascii_case(&target) && o.2 == args) {
            out.push((name, target, args));
        }
    }
    out.sort();
    out
}

/// What is installed in an environment, to compare before and after an installer.
pub struct Programs {
    shortcuts: Vec<(String, String, String)>,
    files: Vec<PathBuf>,
}
pub fn programs(p: &Paths, id: &str) -> Programs {
    fn walk(d: &Path, depth: u8, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let path = e.path();
            if e.file_type().is_ok_and(|t| t.is_dir()) && depth < 4 {
                walk(&path, depth + 1, out);
            } else if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe")) && out.len() < 4000 {
                out.push(path);
            }
        }
    }
    let c = p.prefix(id).join("drive_c");
    let mut files = vec![];
    for d in ["Program Files", "Program Files (x86)"] {
        walk(&c.join(d), 0, &mut files);
    }
    Programs { shortcuts: shortcuts(p, id), files }
}
/// New Start menu entries, or new windowed programs when an installer made no shortcuts.
pub fn new_programs(p: &Paths, id: &str, before: &Programs) -> Vec<(String, String, String)> {
    let after = programs(p, id);
    let new: Vec<_> = after.shortcuts.into_iter().filter(|s| !before.shortcuts.contains(s)).collect();
    if !new.is_empty() {
        return new;
    }
    let side = ["unins", "setup", "crash", "update", "helper"];
    after
        .files
        .into_iter()
        .filter(|f| !before.files.contains(f))
        .filter(|f| !side.iter().any(|s| f.file_name().unwrap_or_default().to_string_lossy().to_lowercase().contains(s)))
        .filter_map(|f| {
            let i = winos_core::pe::inspect(&f).ok().filter(|i| i.gui)?;
            let stem = f.file_stem()?.to_string_lossy().into_owned();
            Some((if i.product.is_empty() { stem } else { i.product }, windows_path(p, id, &f)?, String::new()))
        })
        .take(12)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_paths_map_both_ways_and_stay_inside() {
        let base = std::env::temp_dir().join(format!("winos-env-{}", std::process::id()));
        let p = Paths::new(&base);
        let app = p.prefix("main").join("drive_c/Program Files/App");
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(app.join("App.EXE"), b"").unwrap();
        let h = host_path(&p, "main", "c:\\program files\\app\\app.exe").unwrap();
        assert_eq!(h, app.join("App.EXE"));
        assert_eq!(windows_path(&p, "main", &h).unwrap(), "C:\\Program Files\\App\\App.EXE");
        assert!(host_path(&p, "main", "C:\\..\\..\\x").is_none());
        assert!(host_path(&p, "main", "Z:\\etc").is_none());
        std::fs::remove_dir_all(base).unwrap();
    }
    #[test]
    fn deleting_never_leaves_the_environment_folder() {
        let base = std::env::temp_dir().join(format!("winos-del-{}", std::process::id()));
        let p = Paths::new(&base);
        std::fs::create_dir_all(p.env("a")).unwrap();
        std::fs::create_dir_all(p.shared()).unwrap();
        assert!(delete(&p, "..").is_err());
        symlink(p.shared(), p.env("b")).unwrap();
        assert!(delete(&p, "b").is_err());
        delete(&p, "a").unwrap();
        assert!(p.shared().exists());
        std::fs::remove_dir_all(base).unwrap();
    }
    #[test]
    fn no_vulkan_means_no_3d() {
        use Graphics::{Bridge, Software, Turnip};
        assert_eq!(resolve_directx(DirectX::Auto, Turnip), DirectX::Dxvk2);
        assert_eq!(resolve_directx(DirectX::Auto, Bridge), DirectX::Dxvk1);
        assert_eq!(resolve_directx(DirectX::Dxvk2, Bridge), DirectX::Dxvk2);
        assert_eq!(resolve_directx(DirectX::WineGl, Bridge), DirectX::WineGl);
        assert_eq!(resolve_directx(DirectX::Dxvk1, Software), DirectX::WineGl);
        assert_eq!(resolve_directx(DirectX::Auto, Software), DirectX::WineGl);
        assert_eq!(resolve_directx(DirectX::Gdi, Software), DirectX::Gdi);
        assert_eq!(resolve_directx(DirectX::WineD3D, Turnip), DirectX::WineD3D);
    }
}
