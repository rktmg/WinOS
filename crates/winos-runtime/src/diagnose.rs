//! Turns the facts left by a failed start into a sentence the user can act on.

/// What is known about a run that never showed a window.
#[derive(Default)]
pub struct Facts<'a> {
    pub log: &'a str,
    pub code: Option<i32>,
    /// Signal that ended Box64, if it did not exit by itself.
    pub signal: Option<i32>,
    /// Lower-case DLL names from the program's import table.
    pub imports: &'a [String],
    pub dotnet: bool,
    /// Whether Direct3D through Vulkan is available.
    pub three_d: bool,
}

/// Lines worth showing: without Wine's and Box64's routine messages.
pub fn relevant(log: &str) -> Vec<&str> {
    const ROUTINE: [&str; 5] = ["esync:", "winediag:getaddrinfo", "start_debugger", "winedbg", "Wine Developers Guide"];
    log.lines().map(str::trim).filter(|l| !l.is_empty() && !ROUTINE.iter().any(|r| l.contains(r))).collect()
}

/// The most likely reason, or `None` when the facts do not show one. Never guesses.
pub fn explain(f: &Facts) -> Option<String> {
    if let Some(s) = f.signal {
        return Some(match s {
            libc::SIGSYS => "Android blocked a system call that Box64 needs (signal 31).".into(),
            libc::SIGKILL => "Android stopped it (signal 9). This happens when memory is low or a battery saver ends background work.".into(),
            s => format!("Box64 itself stopped with signal {s}. Try another Box64 version or the Stable CPU preset."),
        });
    }
    let missing: Vec<&str> =
        f.log.lines().filter(|l| l.contains("import_dll") && l.contains("not found")).filter_map(|l| l.split("Library ").nth(1)?.split(" (which").next()).collect();
    if let Some(m) = missing.first() {
        let more = if missing.len() > 1 { format!(" and {} more", missing.len() - 1) } else { String::new() };
        let low = m.to_lowercase();
        let from = if low.starts_with("msvc") || low.starts_with("vcruntime") || low.starts_with("mfc") {
            "It is part of the Microsoft Visual C++ Redistributable. Install that in the same environment."
        } else {
            "Copy the whole program folder as a ZIP file, or run the program's installer."
        };
        return Some(format!("{m}{more} is missing. {from}"));
    }
    if f.dotnet || f.log.contains("Wine Mono") || f.log.contains("mscoree") {
        return Some("It is a .NET program. It needs Wine Mono, which is not included.".into());
    }
    if f.log.contains("is not owned by you") {
        return Some("The environment belongs to another user account. Reset the environment.".into());
    }
    let uses = |names: &[&str]| f.imports.iter().any(|i| names.iter().any(|n| i.starts_with(n)));
    let graphics = if uses(&["opengl32", "glu32"]) {
        Some("OpenGL, which WinOS does not support yet")
    } else if !f.three_d && uses(&["d3d", "dxgi", "vulkan-1"]) {
        Some("Direct3D or Vulkan, which needs a Qualcomm Adreno 6xx or 7xx chip")
    } else {
        None
    };
    // Many ordinary programs link to graphics libraries and run without them, so this is only a possibility.
    let maybe = graphics.map(|g| format!(" It can use {g}. That may or may not be the reason.")).unwrap_or_default();
    if ["Unhandled page fault", "Unhandled exception", "unhandled exception", "Unhandled illegal instruction", "Unhandled stack overflow"].iter().any(|t| f.log.contains(t)) {
        return Some(format!("The program crashed while starting.{maybe} Please share the report from Diagnostics."));
    }
    if !maybe.is_empty() {
        return Some(format!("It closed by itself.{maybe}"));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    // Copied from a real run of a program with a missing library.
    const MISSING: &str = "esync: up and running.\n002c:err:winediag:getaddrinfo Failed to resolve your host name IP\n0108:err:module:import_dll Library nothere.dll (which is needed by L\"D:\\\\missingdll.exe\") not found\n0108:err:module:loader_init Importing dlls for L\"D:\\\\missingdll.exe\" failed, status c0000135\n";

    #[test]
    fn a_missing_library_is_named() {
        assert!(explain(&Facts { log: MISSING, code: Some(0), ..Facts::default() }).unwrap().starts_with("nothere.dll is missing"));
        let vc = MISSING.replace("nothere.dll", "MSVCP140.dll");
        assert!(explain(&Facts { log: &vc, ..Facts::default() }).unwrap().contains("Visual C++"));
    }
    #[test]
    fn signals_are_not_hidden() {
        for (s, w) in [(31, "blocked"), (9, "memory"), (11, "signal 11")] {
            assert!(explain(&Facts { signal: Some(s), ..Facts::default() }).unwrap().contains(w));
        }
    }
    #[test]
    fn graphics_needs_are_taken_from_the_program() {
        let d = ["kernel32.dll".to_string(), "d3d11.dll".into()];
        assert!(explain(&Facts { imports: &d, ..Facts::default() }).unwrap().contains("Adreno"));
        assert_eq!(explain(&Facts { imports: &d, three_d: true, ..Facts::default() }), None);
        assert!(explain(&Facts { imports: &["opengl32.dll".into()], three_d: true, ..Facts::default() }).unwrap().contains("OpenGL"));
    }
    #[test]
    fn a_crash_is_not_blamed_on_graphics() {
        // From NextStudio on a phone without 3D. The real cause was a fault in Wine's sound driver.
        let log = "0108:err:winediag:wined3d_dll_init Disabling 3D support.\nwine: Unhandled page fault on write access to 0000003900000038 at address 00006FFFFE3ED01F (thread 0108), starting debugger...\n";
        let e = explain(&Facts { log, imports: &["dxgi.dll".into()], ..Facts::default() }).unwrap();
        assert!(e.starts_with("The program crashed") && e.contains("may or may not"));
        // The line that names the crash must be shown.
        assert!(relevant(log).iter().any(|l| l.contains("page fault")));
    }
    #[test]
    fn unknown_reasons_stay_unknown_and_noise_is_left_out() {
        assert_eq!(explain(&Facts { log: "esync: up and running.\n", code: Some(0), ..Facts::default() }), None);
        assert_eq!(relevant(MISSING).len(), 2);
    }
}
