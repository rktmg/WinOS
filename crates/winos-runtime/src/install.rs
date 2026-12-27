//! Installs the bundled runtime into private storage and tracks optional components.
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use winos_core::archive::{extract_tzst, Options};
use winos_core::assets::Assets;
use winos_core::paths::{disk_space, Paths};
use winos_core::{invalid, Error, IoContext, Result};

/// Raise when the bundled runtime changes; existing installs then refresh system files.
pub const RUNTIME_VERSION: &str = "2";
pub const WINE_VERSION: &str = "10.10";
pub const DEFAULT_BOX64: &str = "0.4.4";
pub const TURNIP_VERSION: &str = "26.2.0";
/// OpenGL library built by `scripts/build-mesa.sh`: llvmpipe, softpipe and Zink.
pub const MESA_VERSION: &str = "25.2.8";
/// Present only with the current build of that library; 0.5.0 and older had one without Zink in it.
pub const MESA_MARK: &str = "usr/lib/winos-mesa-r2";
/// Guest half of the Vulkan bridge, built by `scripts/build-vkguest.sh`.
pub const VKBRIDGE_VERSION: &str = "1";
/// The Wine Mono release that Wine 10.10 asks for.
pub const MONO_VERSION: &str = "10.1.0";
const NEED_MB: u64 = 1200;

pub type Progress<'a> = &'a mut dyn FnMut(f32, &str);

pub fn installed(p: &Paths) -> Option<String> {
    let v = std::fs::read_to_string(p.rootfs_marker()).ok()?;
    Some(v.trim().to_string())
}
pub fn is_ready(p: &Paths) -> bool {
    installed(p).as_deref() == Some(RUNTIME_VERSION)
}
/// Files that must exist for the runtime to start. Returns what is missing.
pub fn verify(p: &Paths) -> Vec<String> {
    let r = p.rootfs();
    [
        "usr/local/bin/box64",
        "usr/lib/ld-linux-aarch64.so.1",
        "usr/lib/libc.so.6",
        "opt/wine/bin/wine",
        "opt/wine/bin/wineserver",
        "opt/wine/lib/wine/x86_64-unix/ntdll.so",
        "opt/wine/lib/wine/x86_64-unix/winex11.so",
        "opt/wine/lib/wine/x86_64-windows/ntdll.dll",
        "opt/wine/lib/wine/i386-windows/ntdll.dll",
        "etc/config.box64rc",
        "usr/lib/libGL.so.1.7.0",
        "opt/wine/share/wine/mono/wine-mono-10.1.0/bin/libmono-2.0-x86.dll",
        "opt/wine/share/wine/mono/wine-mono-10.1.0/bin/libmono-2.0-x86_64.dll",
        "opt/wine/share/wine/mono/wine-mono-10.1.0/support/winemono-support.msi",
    ]
    .iter()
    .filter(|f| std::fs::metadata(r.join(f)).map_or(true, |m| m.len() == 0))
    .map(|f| f.to_string())
    .collect()
}

fn step(a: &Assets, name: &str, dest: &Path, opt: &Options, cancel: &AtomicBool, range: (f32, f32), text: &str, pr: Progress) -> Result<Vec<PathBuf>> {
    let (r, size) = a.open(name)?;
    let mut last = -1.0f32;
    extract_tzst(r, dest, opt, cancel, &mut |n| {
        let f = range.0 + (range.1 - range.0) * n as f32 / size.max(1) as f32;
        if f - last > 0.004 {
            last = f;
            pr(f, text);
        }
    })
}

/// Extracts the runtime. The version marker is written last, so an interrupted install is repeated.
pub fn install(p: &Paths, a: &Assets, cancel: &AtomicBool, pr: Progress) -> Result<()> {
    std::fs::create_dir_all(&p.files).ctx("Could not create the app folder")?;
    if let Some((free, _)) = disk_space(&p.files) {
        if free >> 20 < NEED_MB {
            return Err(Error::NoSpace { need_mb: NEED_MB, free_mb: free >> 20 });
        }
    }
    let _ = std::fs::remove_file(p.rootfs_marker());
    let root = p.rootfs();
    if root.exists() {
        pr(0.0, "Removing old system files");
        // Environments live outside the rootfs, so user data is not affected.
        std::fs::remove_dir_all(&root).ctx("Could not remove old system files")?;
    }
    let opt = Options { relocate: true, filter: None };
    step(a, "runtime/rootfs.tzst", &root, &opt, cancel, (0.0, 0.66), "Installing Wine and libraries", pr)?;
    step(a, "runtime/extras.tzst", &root, &opt, cancel, (0.66, 0.68), "Installing audio and cursors", pr)?;
    step(a, &format!("runtime/mesa-{MESA_VERSION}.tzst"), &root, &opt, cancel, (0.68, 0.76), "Installing OpenGL", pr)?;
    step(a, &format!("runtime/mono-{MONO_VERSION}.tzst"), &root, &opt, cancel, (0.76, 0.95), "Installing .NET support (Wine Mono)", pr)?;
    step(a, &format!("runtime/box64-{DEFAULT_BOX64}.tzst"), &root, &opt, cancel, (0.95, 1.0), "Installing Box64", pr)?;
    finish_box64(p)?;
    crate::patches::apply(p)?;
    std::fs::write(root.join("etc/config.box64rc"), a.read("runtime/default.box64rc")?).ctx("Could not write the Box64 settings")?;
    std::fs::create_dir_all(p.tmp()).ctx("Could not create the temporary folder")?;
    let missing = verify(p);
    if !missing.is_empty() {
        return invalid(format!("The runtime is incomplete: {}", missing.join(", ")));
    }
    std::fs::write(root.join(".box64"), DEFAULT_BOX64).ctx("Could not finish the installation")?;
    std::fs::write(p.rootfs_marker(), RUNTIME_VERSION).ctx("Could not finish the installation")
}
fn finish_box64(p: &Paths) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let f = p.rootfs().join("usr/local/bin/box64");
    std::fs::set_permissions(f, std::fs::Permissions::from_mode(0o700)).ctx("Could not prepare Box64")
}

/// Copies the DLLs that every prefix shares from the Wine installation.
pub fn copy_common_dlls(p: &Paths, a: &Assets, windows: &Path) -> Result<()> {
    let j: Value = serde_json::from_slice(&a.read("runtime/common_dlls.json")?).map_err(std::io::Error::other).ctx("Damaged DLL list")?;
    for (key, src) in [("system32", "x86_64-windows"), ("syswow64", "i386-windows")] {
        let (from, to) = (p.rootfs().join("opt/wine/lib/wine").join(src), windows.join(key));
        std::fs::create_dir_all(&to).ctx("Could not create the Windows folder")?;
        for n in j[key].as_array().into_iter().flatten().filter_map(Value::as_str) {
            let Some(d) = winos_core::paths::join_inside(&to, Path::new(n)) else { continue };
            if from.join(n).is_file() {
                std::fs::copy(from.join(n), d).ctx("Could not copy Windows files")?;
            }
        }
    }
    Ok(())
}
/// Puts Wine's own version of the given DLLs back.
pub fn restore_builtin(p: &Paths, windows: &Path, names: &[&str]) -> Result<()> {
    for (sys, src) in [("system32", "x86_64-windows"), ("syswow64", "i386-windows")] {
        for n in names {
            let from = p.rootfs().join("opt/wine/lib/wine").join(src).join(n);
            let to = windows.join(sys).join(n);
            if from.is_file() {
                std::fs::copy(from, to).ctx("Could not restore a Windows file")?;
            } else {
                let _ = std::fs::remove_file(to);
            }
        }
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Component {
    /// `box64`, `dxvk`, `vkd3d` or `turnip`.
    pub kind: String,
    pub version: String,
    pub bundled: bool,
}
fn split_name(f: &str) -> Option<(String, String)> {
    let (k, v) = f.strip_suffix(".tzst")?.split_once('-')?;
    let ok = matches!(k, "box64" | "dxvk" | "vkd3d" | "turnip") && !v.is_empty() && v.len() < 40 && v.bytes().all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b));
    ok.then(|| (k.into(), v.into()))
}
pub fn components(p: &Paths) -> Vec<Component> {
    let mut v: Vec<Component> = [("box64", DEFAULT_BOX64), ("dxvk", "2.4.1"), ("dxvk", "1.10.3"), ("vkd3d", "2.14.1"), ("turnip", TURNIP_VERSION)]
        .iter()
        .map(|(k, v)| Component { kind: k.to_string(), version: v.to_string(), bundled: true })
        .collect();
    for e in std::fs::read_dir(p.components()).into_iter().flatten().flatten() {
        if let Some((kind, version)) = e.file_name().to_str().and_then(split_name) {
            if !v.iter().any(|c| c.kind == kind && c.version == version) {
                v.push(Component { kind, version, bundled: false });
            }
        }
    }
    v
}
/// Checks an imported component archive by unpacking it to a scratch folder, then keeps it.
pub fn import_component(p: &Paths, file: &Path, name: &str, cancel: &AtomicBool) -> Result<Component> {
    let Some((kind, version)) = split_name(name) else {
        return invalid("Component files are named like box64-0.4.5.tzst, dxvk-2.6.1.tzst, vkd3d-3.0b.tzst or turnip-26.0.3.tzst");
    };
    let want = match kind.as_str() {
        "box64" => "usr/local/bin/box64",
        "turnip" => "usr/lib/libvulkan_freedreno.so",
        "vkd3d" => "system32/d3d12.dll",
        _ => "system32/d3d9.dll",
    };
    let scratch = p.components().join(".check");
    let _ = std::fs::remove_dir_all(&scratch);
    let f = std::fs::File::open(file).ctx("Could not open the component")?;
    let r = extract_tzst(f, &scratch, &Options::default(), cancel, &mut |_| {});
    let good = scratch.join(want).is_file();
    let _ = std::fs::remove_dir_all(&scratch);
    r?;
    if !good {
        return invalid(format!("This file does not contain a valid {kind} component"));
    }
    std::fs::create_dir_all(p.components()).ctx("Could not store the component")?;
    std::fs::copy(file, p.components().join(format!("{kind}-{version}.tzst"))).ctx("Could not store the component")?;
    Ok(Component { kind, version, bundled: false })
}
/// Unpacks a component from the package or from imported files.
pub fn apply_component(p: &Paths, a: &Assets, kind: &str, version: &str, dest: &Path) -> Result<()> {
    let name = format!("{kind}-{version}.tzst");
    let opt = Options { relocate: true, filter: None };
    let cancel = AtomicBool::new(false);
    let own = p.components().join(&name);
    if own.is_file() {
        let f = std::fs::File::open(own).ctx("Could not open the component")?;
        extract_tzst(f, dest, &opt, &cancel, &mut |_| {})?;
    } else {
        extract_tzst(a.open(&format!("runtime/{name}"))?.0, dest, &opt, &cancel, &mut |_| {})?;
    }
    Ok(())
}
/// Switches the Box64 build when the setting changed.
pub fn select_box64(p: &Paths, a: &Assets, version: &str) -> Result<()> {
    let mark = p.rootfs().join(".box64");
    if std::fs::read_to_string(&mark).is_ok_and(|v| v == version) {
        return Ok(());
    }
    let _ = std::fs::remove_file(&mark);
    apply_component(p, a, "box64", version, &p.rootfs())?;
    finish_box64(p)?;
    std::fs::write(mark, version).ctx("Could not switch Box64")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn component_names() {
        assert_eq!(split_name("box64-0.4.5.tzst"), Some(("box64".into(), "0.4.5".into())));
        assert_eq!(split_name("vkd3d-3.0b.tzst"), Some(("vkd3d".into(), "3.0b".into())));
        assert_eq!(split_name("dxvk-../../x.tzst"), None);
        assert_eq!(split_name("other-1.tzst"), None);
    }
}
