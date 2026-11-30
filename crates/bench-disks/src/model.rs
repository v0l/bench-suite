use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::{fs, io};

pub const DEFAULT_MEDIA: &str = "/media/bench";
pub const REGISTRY: &str = "/var/lib/bench/disks.toml";

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct Registry {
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
    #[serde(default)]
    pub auto: bool,
    #[serde(default)]
    pub last_seen: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub struct Row {
    pub uuid: String,
    pub label: String,
    pub model: String,
    pub size: u64,
    pub fstype: String,
    pub device: String,
    pub supported: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub known: bool,
    pub auto: bool,
    pub writable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mountpoint: Option<String>,
    #[serde(default)]
    pub dirty_read_only: bool,
    pub stick: bool,
}

impl Registry {
    pub fn path() -> PathBuf {
        std::env::var_os("BENCH_DISKS_REGISTRY")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(REGISTRY))
    }

    pub fn load() -> Result<Self, io::Error> {
        match fs::read_to_string(Self::path()) {
            Ok(text) => Ok(Self::parse(&text)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        toml::from_str(text).map_err(|e| e.to_string())
    }

    pub fn save(&self) -> Result<(), io::Error> {
        let text = toml::to_string_pretty(self).map_err(|e| io::Error::other(e.to_string()))?;
        Self::path()
            .parent()
            .map_or(Ok(()), |d| fs::create_dir_all(d))?;
        atomic_write(&Self::path(), text.as_bytes())
    }

    pub fn get(&self, uuid: &str) -> Option<&Disk> {
        self.disks.iter().find(|d| d.uuid == uuid)
    }

    pub fn entry(&mut self, disk: &Disk) -> &mut Disk {
        match self.disks.iter().position(|d| d.uuid == disk.uuid) {
            Some(i) => &mut self.disks[i],
            None => {
                self.disks.push(disk.clone());
                self.disks.last_mut().unwrap()
            }
        }
    }

    pub fn remove(&mut self, uuid: &str) -> Option<Disk> {
        let i = self.disks.iter().position(|d| d.uuid == uuid)?;
        Some(self.disks.remove(i))
    }
}

pub fn atomic_write(path: &Path, data: &[u8]) -> Result<(), io::Error> {
    let tmp = path.parent().unwrap_or(Path::new(".")).join(format!(
        ".{}.tmp",
        path.file_name().unwrap().to_string_lossy()
    ));
    fs::write(&tmp, data)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

fn slug(label: &str) -> String {
    let mut out = String::new();
    for c in label.chars().take(24) {
        out.push(if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' });
    }
    out.trim_matches('-').to_lowercase()
}

pub fn default_path(uuid: &str, label: &str, fstype: &str) -> String {
    let name = if !label.is_empty() { slug(label) } else { slug(fstype) };
    let name = if name.is_empty() { "disk" } else { name.as_str() };
    let tail = &uuid[..uuid.len().min(8).max(1)];
    format!("{DEFAULT_MEDIA}/{name}-{tail}")
}

pub fn clean(path: &str) -> Option<String> {
    let p = Path::new(path);
    if p.is_dir() {
        let empty = fs::read_dir(p).map(|mut d| d.next().is_none()).unwrap_or(false);
        if empty {
            let _ = fs::remove_dir(p);
            return Some(path.to_string());
        }
    }
    None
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
