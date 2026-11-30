use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::{fs, io};

pub const DEFAULT_MEDIA: &str = "/media/bench";
pub const REGISTRY: &str = "/var/lib/bench/disks.toml";
pub const TOOLS_FOLDER: &str = "bench-tools";

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct Registry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub disks: Vec<Disk>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Disk {
    pub uuid: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub fstype: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub writable: bool,
    #[serde(default = "yes")]
    pub auto: bool,
    #[serde(default)]
    pub last_seen: String,
}

fn yes() -> bool {
    true
}

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct Row {
    pub uuid: String,
    pub object: String,
    pub label: String,
    pub model: String,
    pub size: u64,
    pub fstype: String,
    pub device: String,
    pub supported: bool,
    pub present: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub known: bool,
    pub auto: bool,
    pub writable: bool,
    pub locked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mountpoint: Option<String>,
    pub mounted_ro: bool,
    #[serde(default)]
    pub top_not_ours: bool,
    pub dirty: bool,
    pub tools: bool,
}

impl Row {
    pub fn name(&self) -> String {
        if !self.label.is_empty() {
            self.label.clone()
        } else if !self.model.is_empty() {
            self.model.clone()
        } else if !self.device.is_empty() {
            self.device.clone()
        } else {
            short_uuid(&self.uuid)
        }
    }

    pub fn state(&self) -> String {
        if !self.present {
            return "not in this machine".into();
        }
        if self.locked {
            return "locked, type the passphrase to read it".into();
        }
        if let Some(note) = &self.note {
            return note.clone();
        }
        match &self.mountpoint {
            Some(m) if self.dirty && self.mounted_ro => {
                format!("mounted read-only at {m} because the disk was not shut down cleanly")
            }
            Some(m) if self.mounted_ro => format!("mounted read-only at {m}"),
            Some(m) if self.top_not_ours => format!(
                "mounted at {m}, writes allowed, but its top folder belongs to another user: write inside a folder you own"
            ),
            Some(m) => format!("mounted at {m}, writes allowed"),
            None if self.dirty => {
                "not mounted, the disk was not shut down cleanly so it will mount read-only".into()
            }
            None => "not mounted".into(),
        }
    }
}

impl Registry {
    pub fn default_path() -> PathBuf {
        std::env::var_os("BENCH_DISKS_REGISTRY")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(REGISTRY))
    }

    pub fn load(path: &Path) -> Result<Self, io::Error> {
        match fs::read_to_string(path) {
            Ok(text) => Self::parse(&text).map_err(io::Error::other),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        toml::from_str(text).map_err(|e| e.to_string())
    }

    pub fn save(&self, path: &Path) -> Result<(), io::Error> {
        let text = toml::to_string_pretty(self).map_err(|e| io::Error::other(e.to_string()))?;
        atomic_write(path, text.as_bytes())
    }

    pub fn get(&self, uuid: &str) -> Option<&Disk> {
        self.disks.iter().find(|d| d.uuid == uuid)
    }

    pub fn get_mut(&mut self, uuid: &str) -> Option<&mut Disk> {
        self.disks.iter_mut().find(|d| d.uuid == uuid)
    }

    pub fn upsert(&mut self, disk: Disk) -> &mut Disk {
        match self.disks.iter().position(|d| d.uuid == disk.uuid) {
            Some(i) => {
                self.disks[i] = disk;
                &mut self.disks[i]
            }
            None => {
                self.disks.push(disk);
                self.disks.last_mut().expect("just pushed")
            }
        }
    }

    pub fn remove(&mut self, uuid: &str) -> Option<Disk> {
        let i = self.disks.iter().position(|d| d.uuid == uuid)?;
        Some(self.disks.remove(i))
    }

    pub fn tools_uuid(&self) -> Option<&str> {
        let dir = self.tools_dir.as_deref()?;
        self.disks
            .iter()
            .filter(|d| !d.path.is_empty() && Path::new(dir).starts_with(&d.path))
            .max_by_key(|d| d.path.len())
            .map(|d| d.uuid.as_str())
    }
}

pub fn atomic_write(path: &Path, data: &[u8]) -> Result<(), io::Error> {
    let target = match fs::read_link(path) {
        Ok(link) if link.is_relative() => path.parent().unwrap_or(Path::new("/")).join(link),
        Ok(link) => link,
        Err(_) => path.to_path_buf(),
    };
    let dir = target.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = dir.join(format!(".{name}.tmp"));
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
    }
    fs::rename(&tmp, &target)?;
    if let Ok(d) = fs::File::open(dir) {
        let _ = d.sync_all();
    }
    Ok(())
}

fn slug(label: &str) -> String {
    let mut out = String::new();
    for c in label.chars().take(24) {
        out.push(if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' });
    }
    out.trim_matches('_').to_string()
}

pub fn default_path(uuid: &str, label: &str, fstype: &str) -> String {
    let name = if slug(label).is_empty() { slug(fstype) } else { slug(label) };
    let name = if name.is_empty() { "disk".to_string() } else { name };
    let tail: String = uuid.chars().filter(|c| c.is_ascii_alphanumeric()).take(8).collect();
    let tail = tail.to_lowercase();
    format!("{DEFAULT_MEDIA}/{name}_{tail}")
}

pub fn clean_path(p: &str) -> Option<String> {
    let p = p.trim();
    let p = if p.len() > 1 { p.trim_end_matches('/') } else { p };
    let path = Path::new(p);
    if !path.is_absolute() || p == "/" {
        return None;
    }
    if path.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
        return None;
    }
    if p.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    Some(p.to_string())
}

pub fn remove_empty_dir(path: &str) -> bool {
    let p = Path::new(path);
    let empty = fs::read_dir(p).map(|mut d| d.next().is_none()).unwrap_or(false);
    empty && fs::remove_dir(p).is_ok()
}

pub fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (y, m, d) = civil_from_days(secs as i64 / 86_400);
    format!("{y:04}-{m:02}-{d:02}")
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}

pub fn short_uuid(uuid: &str) -> String {
    uuid.chars().take(8).collect()
}

pub fn size_text(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1000.0 && i < UNITS.len() - 1 {
        v /= 1000.0;
        i += 1;
    }
    if i == 0 { format!("{bytes} B") } else { format!("{v:.1} {}", UNITS[i]) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_registry_round_trips_and_defaults_auto_on() {
        let text = "tools_dir = \"/media/bench/data_1/bench-tools\"\n\n[[disks]]\nuuid = \"1234-ABCD\"\nlabel = \"DATA\"\nfstype = \"exfat\"\npath = \"/media/bench/data_1\"\nwritable = true\nlast_seen = \"2026-11-30\"\n";
        let reg = Registry::parse(text).unwrap();
        assert!(reg.disks[0].auto);
        assert!(reg.disks[0].writable);
        assert_eq!(reg.tools_uuid(), Some("1234-ABCD"));
        let again = Registry::parse(&toml::to_string_pretty(&reg).unwrap()).unwrap();
        assert_eq!(again, reg);
    }

    #[test]
    fn saving_through_a_symlink_keeps_the_link() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("bench-disks")).unwrap();
        let link = dir.path().join("disks.toml");
        std::os::unix::fs::symlink("bench-disks/disks.toml", &link).unwrap();
        let mut reg = Registry::default();
        reg.upsert(Disk {
            uuid: "u1".into(),
            label: String::new(),
            fstype: "ext4".into(),
            path: "/media/bench/x".into(),
            writable: false,
            auto: true,
            last_seen: today(),
        });
        reg.save(&link).unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
        assert_eq!(Registry::load(&link).unwrap(), reg);
        assert!(dir.path().join("bench-disks/disks.toml").is_file());
    }

    #[test]
    fn default_paths_are_safe_names_under_media_bench() {
        assert_eq!(
            default_path("1a2b3c4d-0000", "My Photos!", "ext4"),
            "/media/bench/my_photos_1a2b3c4d"
        );
        assert_eq!(default_path("ABCD-1234", "", "exfat"), "/media/bench/exfat_abcd1234");
        assert_eq!(clean_path(" /media/bench/x/ "), Some("/media/bench/x".into()));
        assert_eq!(clean_path("relative"), None);
        assert_eq!(clean_path("/media/../etc"), None);
        assert_eq!(clean_path("/"), None);
        assert_eq!(clean_path("/media/a b"), None);
    }

    #[test]
    fn dates_are_civil() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(20_787), (2026, 11, 30));
    }
}
