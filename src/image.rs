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
    fn the_seed_folder_is_read_from_the_image_config() {
        let text = "# bench suite usb image\nversion = \"v0.9.1\"\nseed = \"/usr/lib/bench-suite/seed\" # tools\n";
        assert_eq!(parse(text), Some(PathBuf::from("/usr/lib/bench-suite/seed")));
        assert_eq!(parse("seeds = \"/x\"\n"), None);
        assert_eq!(parse("seed = \"\"\n"), None);
        assert_eq!(parse(""), None);
    }
}
