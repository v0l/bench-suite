use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const CONFIG: &str = "/etc/bench-suite/image.toml";

pub fn seed() -> Option<&'static Path> {
    static SEED: OnceLock<Option<PathBuf>> = OnceLock::new();
    SEED.get_or_init(|| std::fs::read_to_string(CONFIG).ok().and_then(|t| parse(&t))).as_deref()
}

pub fn seeded(path: &Path) -> bool {
    let Some(seed) = seed() else { return false };
    let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    real.starts_with(seed)
}

pub fn announce_first_frame() {
    static SAID: OnceLock<()> = OnceLock::new();
    if seed().is_none() || SAID.set(()).is_err() {
        return;
    }
    let uptime = std::fs::read_to_string("/proc/uptime").unwrap_or_default();
    let since_boot = uptime.split_whitespace().next().unwrap_or("?");
    eprintln!("bench-suite: first frame {since_boot}s after kernel start");
}

pub fn gpu_report(
    name: &str,
    backend: &str,
    kind: &str,
    driver: &str,
    driver_info: &str,
) -> String {
    let driver = [driver, driver_info]
        .iter()
        .filter(|part| !part.trim().is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ");
    let driver = if driver.is_empty() { "unknown".to_string() } else { driver };
    format!("bench-suite: gpu {name} | backend {backend} | type {kind} | driver {driver}")
}

pub fn announce_gpu(state: Option<&eframe::egui_wgpu::RenderState>) -> String {
    let line = match state {
        Some(state) => {
            let info = state.adapter.get_info();
            gpu_report(
                &info.name,
                &format!("{:?}", info.backend),
                &format!("{:?}", info.device_type),
                &info.driver,
                &info.driver_info,
            )
        }
        None => "bench-suite: gpu none | backend none | type none | driver none".to_string(),
    };
    eprintln!("{line}");
    line
}

pub fn parse(text: &str) -> Option<PathBuf> {
    text.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        if key.trim() != "seed" {
            return None;
        }
        let value = value.split('#').next()?.trim().trim_matches('"').trim();
        (!value.is_empty()).then(|| PathBuf::from(value))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gpu_report_names_adapter_and_backend() {
        let line = gpu_report(
            "llvmpipe (LLVM 19.1.7, 256 bits)",
            "Vulkan",
            "Cpu",
            "llvmpipe",
            "Mesa 25.0.7",
        );
        assert_eq!(
            line,
            "bench-suite: gpu llvmpipe (LLVM 19.1.7, 256 bits) | backend Vulkan | type Cpu | driver llvmpipe Mesa 25.0.7"
        );
        assert!(gpu_report("x", "Gl", "Other", "", " ").ends_with("driver unknown"));
    }

    #[test]
    fn the_usb_scripts_are_committed_executable() {
        let run = std::process::Command::new("git")
            .args(["ls-files", "-s", "--", "usb"])
            .output()
            .expect("run git");
        assert!(run.status.success(), "git ls-files usb: {:?}", run.status);
        let run_directly = [
            "usb/rootfs/usr/lib/bench-suite/launch",
            "usb/rootfs/usr/lib/bench-suite/session",
            "usb/rootfs/usr/lib/bench-suite/focus-launcher",
            "usb/rootfs/usr/lib/bench-suite/open-disks",
            "usb/vnc-shot.py",
        ];
        let mut not_executable = vec![];
        for line in String::from_utf8_lossy(&run.stdout).lines() {
            let (mode, rest) = line.split_once(' ').unwrap();
            let path = rest.split_once('\t').map(|(_, p)| p).unwrap_or_default();
            let script = path.ends_with(".sh") || run_directly.contains(&path);
            if script && mode != "100755" {
                not_executable.push(format!("{path} is {mode} in git"));
            }
        }
        assert!(
            not_executable.is_empty(),
            "the image or CI runs these directly, not executable in git: {}",
            not_executable.join("; ")
        );
    }

    #[test]
    fn the_seed_folder_is_read_from_the_image_config() {
        let text = "# bench suite usb image\nversion = \"v0.9.1\"\nseed = \"/usr/lib/bench-suite/seed\" # tools\n";
        assert_eq!(parse(text), Some(PathBuf::from("/usr/lib/bench-suite/seed")));
        assert_eq!(parse("seeds = \"/x\"\n"), None);
        assert_eq!(parse("seed = \"\"\n"), None);
        assert_eq!(parse(""), None);
    }
}
