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
    /// What the system Vulkan driver reported, when the bridge could ask it.
    pub vulkan: Option<Vulkan>,
    /// Lets the bridge use a software driver. Only test tools set this.
    pub allow_software_vulkan: bool,
}

/// The system Vulkan driver, as reported by `winos_vk_probe`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Vulkan {
    pub name: String,
    /// `VkPhysicalDeviceType`; 4 is a processor.
    pub kind: u32,
    pub api: (u32, u32),
    pub driver: String,
    pub bc_textures: bool,
    pub geometry_shader: bool,
    pub swapchain: bool,
    /// Has what Mesa's Zink needs to offer OpenGL over this driver.
    pub zink: bool,
    /// Why nothing could be asked.
    pub error: Option<String>,
}
impl Vulkan {
    pub fn parse(text: &str) -> Self {
        let mut v = Self::default();
        for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
            match key {
                "name" => v.name = value.trim().into(),
                "type" => v.kind = value.parse().unwrap_or(0),
                "api" => {
                    let mut n = value.split('.').map(|n| n.parse().unwrap_or(0));
                    v.api = (n.next().unwrap_or(0), n.next().unwrap_or(0));
                }
                "driver" => v.driver = value.trim().into(),
                "bc" => v.bc_textures = value == "1",
                "geometry" => v.geometry_shader = value == "1",
                "extensions" => v.swapchain = value.split_whitespace().any(|e| e == "VK_KHR_swapchain"),
                "zink" => v.zink = value == "1",
                "error" => v.error = Some(value.trim().into()),
                _ => {}
            }
        }
        v
    }
    /// True when this driver computes on the processor, whatever it is called.
    pub fn software(&self) -> bool {
        let n = self.name.to_lowercase();
        self.kind == 4 || ["llvmpipe", "swiftshader", "softpipe", "lavapipe"].iter().any(|s| n.contains(s))
    }
    /// Why the bridge cannot use this driver.
    pub fn unusable(&self) -> Option<&'static str> {
        if self.error.is_some() || self.name.is_empty() {
            Some("No Vulkan driver answered")
        } else if self.api < (1, 1) {
            Some("The driver is older than Vulkan 1.1")
        } else if !self.swapchain {
            Some("The driver cannot show Vulkan pictures")
        } else {
            None
        }
    }
}

/// How 3D can be drawn on this device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Graphics {
    /// The bundled Turnip driver talks to an Adreno chip directly.
    Turnip,
    /// The phone's own Vulkan driver, reached through the bridge.
    Bridge,
    /// The processor draws.
    Software,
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
    /// Chosen from what the device reports, never from the brand of the chip.
    pub fn graphics(&self) -> Graphics {
        if self.turnip() {
            return Graphics::Turnip;
        }
        match &self.vulkan {
            Some(v) if v.unusable().is_none() && (!v.software() || self.allow_software_vulkan) => Graphics::Bridge,
            _ => Graphics::Software,
        }
    }
    /// Whether OpenGL through Zink can work: it needs more from a driver than Direct3D through DXVK 1.10 does.
    pub fn zink(&self) -> bool {
        match self.graphics() {
            Graphics::Turnip => true,
            Graphics::Bridge => self.vulkan.as_ref().is_some_and(|v| v.zink),
            Graphics::Software => false,
        }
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
    const MALI: &str = "name=Mali-G52 MC2\ntype=1\napi=1.1.177\ndriver=ARM r32\nbc=0\ngeometry=1\nextensions=VK_KHR_swapchain VK_KHR_maintenance1 \n";
    fn with(text: &str) -> Device {
        Device { vulkan: Some(Vulkan::parse(text)), ..Device::default() }
    }
    #[test]
    fn a_capable_vulkan_driver_uses_the_bridge_whatever_the_brand() {
        for name in ["Mali-G52 MC2", "PowerVR Rogue GE8320", "Samsung Xclipse 920", "Unknown GPU"] {
            let d = with(&MALI.replace("Mali-G52 MC2", name));
            assert_eq!(d.graphics(), Graphics::Bridge, "{name}");
        }
        let v = Vulkan::parse(MALI);
        assert_eq!((v.api, v.bc_textures, v.geometry_shader, v.software()), ((1, 1), false, true, false));
    }
    #[test]
    fn a_processor_is_never_reported_as_a_graphics_chip() {
        for text in [MALI.replace("type=1", "type=4"), MALI.replace("Mali-G52 MC2", "SwiftShader Device"), MALI.replace("Mali-G52 MC2", "llvmpipe (LLVM 20)")] {
            let mut d = with(&text);
            assert!(d.vulkan.as_ref().is_some_and(Vulkan::software));
            assert_eq!(d.graphics(), Graphics::Software);
            d.allow_software_vulkan = true;
            assert_eq!(d.graphics(), Graphics::Bridge);
        }
    }
    #[test]
    fn missing_or_old_drivers_fall_back() {
        for text in [MALI.replace("1.1.177", "1.0.3"), MALI.replace("VK_KHR_swapchain", "VK_KHR_other"), "error=no Vulkan device\n".into(), String::new()] {
            assert_eq!(with(&text).graphics(), Graphics::Software, "{text}");
        }
        assert_eq!(Device::default().graphics(), Graphics::Software);
    }
    #[test]
    fn zink_is_offered_only_when_the_driver_can_run_it() {
        assert!(!with(MALI).zink(), "a driver without null descriptors");
        let d = with(&format!("{MALI}\nzink=1\n"));
        assert!(d.zink());
        assert_eq!(d.graphics(), Graphics::Bridge);
        let cpu = with(&format!("{}\nzink=1\n", MALI.replace("type=1", "type=4")));
        assert!(!cpu.zink(), "a processor driver is never offered as acceleration");
    }
}
