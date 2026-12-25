//! What this device offers.
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Device {
    pub model: String,
    pub android: String,
    pub arch: &'static str,
    pub cpu: String,
    pub cores: usize,
    pub memory_mb: u64,
    pub page_size: usize,
    pub gpu: String,
    /// Adreno model number, when the kernel exposes one.
    pub adreno: Option<u32>,
    pub kgsl: bool,
}
impl Device {
    /// Reads the parts available without Android APIs; the Android layer adds names.
    pub fn detect() -> Self {
        let read = |p: &str| std::fs::read_to_string(p).unwrap_or_default();
        let cpuinfo = read("/proc/cpuinfo");
        let field = |k: &str| cpuinfo.lines().rev().find_map(|l| l.split_once(':').filter(|x| x.0.trim() == k).map(|x| x.1.trim().to_string()));
        let mem = read("/proc/meminfo");
        let kb: u64 = mem.lines().find(|l| l.starts_with("MemTotal")).and_then(|l| l.split_whitespace().nth(1)?.parse().ok()).unwrap_or(0);
        let gpu = read("/sys/class/kgsl/kgsl-3d0/gpu_model").trim().to_string();
        let mut d = Self {
            arch: std::env::consts::ARCH,
            cpu: field("Hardware").or_else(|| field("model name")).unwrap_or_else(|| "Unknown processor".into()),
            cores: std::thread::available_parallelism().map_or(1, |n| n.get()),
            memory_mb: kb / 1024,
            // SAFETY: sysconf has no preconditions.
            page_size: unsafe { libc::sysconf(libc::_SC_PAGESIZE) as usize },
            kgsl: Path::new("/dev/kgsl-3d0").exists(),
            ..Self::default()
        };
        d.set_gpu(&gpu);
        d
    }
    /// Accepts kernel names (`Adreno650v2`) and GL names (`Adreno (TM) 650`).
    pub fn set_gpu(&mut self, name: &str) {
        if name.is_empty() {
            return;
        }
        self.gpu = name.into();
        if let Some(i) = name.to_lowercase().find("adreno") {
            let n: String = name[i + 6..].chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit()).collect();
            self.adreno = n.parse().ok().or(self.adreno);
            // Some phones hide the device node from `stat`; a working Adreno driver proves it exists.
            self.kgsl |= cfg!(target_os = "android");
        }
    }
    /// The bundled Turnip driver covers Adreno 6xx and 7xx, and early 8xx support.
    pub fn turnip(&self) -> bool {
        self.kgsl && self.adreno.is_some_and(|a| (600..900).contains(&a))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn adreno_names() {
        for (n, m) in [("Adreno650v2", 650), ("Adreno (TM) 740", 740), ("Adreno (TM) 830", 830)] {
            let mut d = Device { kgsl: true, ..Device::default() };
            d.set_gpu(n);
            assert_eq!(d.adreno, Some(m));
            assert!(d.turnip());
        }
        let mut d = Device { kgsl: true, ..Device::default() };
        d.set_gpu("Mali-G710");
        assert!(!d.turnip());
    }
}
