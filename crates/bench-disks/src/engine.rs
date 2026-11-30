use crate::model::{clean, default_path, short_uuid, today, DEFAULT_MEDIA, Disk, Registry, Row};
use std::collections::BTreeSet;
use std::path::Path;
use std::{fs, io};

pub const STICK_LABELS: [&str; 3] = ["BENCH_EFI", "BENCH_ROOT_A", "BENCH_DATA"];
const SUPPORTED: [&str; 9] = [
    "ext2", "ext3", "ext4", "xfs", "btrfs", "f2fs", "vfat", "exfat", "ntfs",
];

#[derive(Debug, Clone)]
pub struct Block {
    pub uuid: String,
    pub label: String,
    pub model: String,
    pub size: u64,
    pub fstype: String,
    pub device: String,
    pub mounted: Vec<String>,
    pub mounted_ro: bool,
    pub dirty: bool,
}

pub trait Udisks {
    fn blocks(&self) -> Result<Vec<Block>, io::Error>;
    fn mount(&self, device: &str, path: &str, ro: bool) -> Result<(), io::Error>;
    fn unmount(&self, path: &str) -> Result<(), io::Error>;
    fn remount(&self, path: &str, ro: bool) -> Result<(), io::Error>;
}

pub struct Report {
    pub rows: Vec<Row>,
    pub actions: Vec<String>,
}

impl From<io::Error> for EngineError {
    fn from(e: io::Error) -> Self {
        Self(e.to_string())
    }
}

pub struct EngineError(pub String);

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for EngineError {}

pub struct Engine {
    pub registry: Registry,
    pub backend: Box<dyn Udisks>,
}

impl Engine {
    pub fn new(backend: Box<dyn Udisks>) -> Self {
        Self {
            registry: Registry::load().unwrap_or_default(),
            backend,
        }
    }

    fn is_stick(label: &str) -> bool {
        STICK_LABELS.contains(&label)
    }

    fn taken_paths(&self, blocks: &[Block], skip_uuid: Option<&str>) -> BTreeSet<String> {
        let mut used = BTreeSet::new();
        for b in blocks {
            if Some(&b.uuid) == skip_uuid {
                continue;
            }
            for m in &b.mounted {
                used.insert(m.clone());
            }
        }
        let skip_known = skip_uuid.is_some_and(|u| self.registry.get(u).is_some());
        for row in &self.registry.disks {
            if Some(&row.uuid) == skip_uuid {
                continue;
            }
            let present = blocks.iter().any(|b| b.uuid == row.uuid);
            if present && !skip_known {
                continue;
            }
            if fs::metadata(Path(&row.path)).is_ok() {
                used.insert(row.path.clone());
            }
        }
        used
    }

    fn free_path(&self, wanted: &str, taken: &BTreeSet<String>) -> String {
        if !taken.contains(wanted) {
            return wanted.to_string();
        }
        let mut n = 2;
        loop {
            let alt = format!("{wanted}-{n}");
            if !taken.contains(&alt) {
                return alt;
            }
            n += 1;
        }
    }

    fn refresh_meta(reg: &mut Registry, b: &Block) {
        if let Some(entry) = reg.get(&b.uuid) {
            if entry.label != b.label || entry.fstype != b.fstype || entry.last_seen != today() {
                let entry = reg.entry(entry);
                entry.label = b.label.clone();
                entry.fstype = b.fstype.clone();
                entry.last_seen = today();
                let _ = reg.save();
            }
        }
    }

    fn cleanup_missing(&mut self, blocks: &[Block]) {
        for row in self.registry.disks.clone() {
            if blocks.iter().any(|b| b.uuid == row.uuid) {
                continue;
            }
            let _ = clean(&row.path);
        }
    }

    pub fn scan(&mut self) -> Result<Report, EngineError> {
        let blocks = self.backend.blocks()?;
        let present: BTreeSet<&str> = blocks.iter().map(|b| b.uuid.as_str()).collect();
        let mut taken = self.taken_paths(&blocks, None);
        let mut rows = Vec::new();
        let mut actions = Vec::new();

        for b in blocks {
            if Self::is_stick(&b.label) {
                continue;
            }
            let supported = SUPPORTED.contains(&b.fstype.as_str());
            let note = note_for(&b.fstype);
            let mut mountpoint = b.mounted.first().cloned();
            let mut dirty_read_only = b.dirty && b.mounted_ro;

            if let Some(reg) = self.registry.get(&b.uuid) {
                let writable = reg.writable;
                let ro = !writable || b.dirty;
                if let Some(m) = &mountpoint {
                    if m != &reg.path {
                        let _ = self.backend.unmount(m);
                        mountpoint = None;
                        actions.push(format!("unmounted {m}, not its recorded path"));
                    } else if b.mounted_ro != ro && !b.dirty {
                        self.backend.remount(m, ro)?;
                        dirty_read_only = b.dirty;
                        actions.push(
                            if ro {
                                format!("remounted {m} read-only")
                            } else {
                                format!("remounted {m} for writing")
                            },
                        );
                    }
                }
                if mountpoint.is_none() && supported && reg.auto && !b.dirty {
                    let path = self.free_path(&reg.path, &taken);
                    if path != reg.path {
                        let mut entry = self.registry.entry(reg);
                        entry.path = path.clone();
                        let _ = self.registry.save();
                    }
                    match self.backend.mount(&b.device, &path, ro) {
                        Ok(()) => {
                            mountpoint = Some(path.clone());
                            taken.insert(path.clone());
                            dirty_read_only = b.dirty;
                            actions.push(format!("mounted {} at {path}", short_uuid(&b.uuid)));
                        }
                        Err(e) => actions.push(format!("could not mount {}: {e}", short_uuid(&b.uuid))),
                    }
                }
                Self::refresh_meta(&mut self.registry, b);
            }

            let reg = self.registry.get(&b.uuid);
            rows.push(Row {
                uuid: b.uuid.clone(),
                label: b.label.clone(),
                model: b.model.clone(),
                size: b.size,
                fstype: b.fstype.clone(),
                device: b.device.clone(),
                supported,
                note,
                known: reg.is_some(),
                auto: reg.is_some_and(|d| d.auto),
                writable: reg.is_some_and(|d| d.writable),
                path: reg.map(|d| d.path.clone()),
                mountpoint,
                dirty_read_only,
                stick: false,
            });
        }

        for row in self.registry.disks.clone() {
            if present.contains(row.uuid.as_str()) {
                continue;
            }
            rows.push(Row {
                uuid: row.uuid.clone(),
                label: row.label.clone(),
                model: String::new(),
                size: 0,
                fstype: row.fstype.clone(),
                device: String::new(),
                supported: SUPPORTED.contains(&row.fstype.as_str()),
                note: Some("not in this machine".into()),
                known: true,
                auto: row.auto,
                writable: row.writable,
                path: Some(row.path.clone()),
                mountpoint: None,
                dirty_read_only: false,
                stick: false,
            });
        }
        self.cleanup_missing(&blocks);
        rows.sort_by(|a, b| a.uuid.cmp(&b.uuid));
        Ok(Report { rows, actions })
    }

    pub fn mount(&mut self, uuid: &str, path: Option<String>) -> Result<String, EngineError> {
        let blocks = self.backend.blocks()?;
        let b = blocks.iter().find(|b| &b.uuid == uuid).ok_or_else(|| {
            EngineError("no such disk".into())
        })?;
        if !SUPPORTED.contains(&b.fstype.as_str()) {
            return Err(EngineError(format!("{} is not supported yet", b.fstype)));
        }
        if let Some(m) = &b.mounted.first() {
            return Err(EngineError(format!("already mounted at {m}")));
        }
        let reg = self.registry.get(uuid).cloned();
        let wanted = path
            .map(|p| clean_path(&p))
            .or_else(|| reg.as_ref().map(|d| d.path.clone()).filter(|p| !p.is_empty()))
            .unwrap_or_else(|| default_path(&b.uuid, &b.label, &b.fstype));
        let writable = reg.as_ref().map(|d| d.writable).unwrap_or(false);
        let mut disk = Disk {
            uuid: b.uuid.clone(),
            label: b.label.clone(),
            fstype: b.fstype.clone(),
            path: wanted,
            writable,
            auto: true,
            last_seen: today(),
        };
        let taken = self.taken_paths(&blocks, Some(uuid));
        let path = self.free_path(&disk.path, &taken);
        disk.path = path.clone();
        disk.auto = true;
        let entry = self.registry.entry(&disk);
        entry.writable = writable;
        self.backend
            .mount(&b.device, &path, !writable || b.dirty)
            .map_err(|e| EngineError(e.to_string()))?;
        self.registry.save()?;
        Ok(path)
    }

    pub fn unmount(&mut self, uuid: &str) -> Result<String, EngineError> {
        let blocks = self.backend.blocks()?;
        let b = blocks.iter().find(|b| &b.uuid == uuid).ok_or_else(|| {
            EngineError("no such disk".into())
        })?;
        let m = b
            .mounted
            .first()
            .cloned()
            .ok_or_else(|| EngineError("not mounted".into()))?;
        self.backend.unmount(&m)?;
        let path = self
            .registry
            .get(uuid)
            .map(|d| d.path.clone())
            .unwrap_or(m.clone());
        Ok(clean(&path).unwrap_or(m))
    }

    pub fn set_writable(&mut self, uuid: &str, writable: bool) -> Result<String, EngineError> {
        let blocks = self.backend.blocks()?;
        let b = blocks.iter().find(|b| &b.uuid == uuid).ok_or_else(|| {
            EngineError("no such disk".into())
        })?;
        let reg = self.registry.get(uuid).cloned();
        let disk = Disk {
            uuid: b.uuid.clone(),
            label: b.label.clone(),
            fstype: b.fstype.clone(),
            path: reg.as_ref().map(|d| d.path.clone()).unwrap_or_default(),
            writable,
            auto: true,
            last_seen: today(),
        };
        let entry = self.registry.entry(&disk);
        if entry.path.is_empty() {
            entry.path = default_path(&b.uuid, &b.label, &b.fstype);
        }
        let path = entry.path.clone();
        if let Some(m) = &b.mounted.first() {
            self.backend.remount(m, !writable).map_err(|e| EngineError(e.to_string()))?;
        }
        self.registry.save()?;
        Ok(path)
    }

    pub fn set_path(&mut self, uuid: &str, path: String) -> Result<String, EngineError> {
        let path = clean_path(&path);
        let reg = self
            .registry
            .get(uuid)
            .cloned()
            .ok_or_else(|| EngineError("not remembered".into()))?;
        let entry = self.registry.entry(&reg);
        entry.path = path.clone();
        self.registry.save()?;
        Ok(path)
    }

    pub fn forget(&mut self, uuid: &str) -> Result<String, EngineError> {
        let blocks = self.backend.blocks()?;
        if let Some(b) = blocks.iter().find(|b| &b.uuid == uuid) {
            if let Some(m) = b.mounted.first() {
                let _ = self.backend.unmount(m);
            }
        }
        let disk = self
            .registry
            .remove(uuid)
            .ok_or_else(|| EngineError("not remembered".into()))?;
        self.registry.save()?;
        Ok(clean(&disk.path).unwrap_or(disk.path))
    }
}

fn clean_path(p: &str) -> String {
    let p = p.trim().trim_end_matches('/');
    if p.is_empty() {
        DEFAULT_MEDIA.to_string()
    } else {
        p.to_string()
    }
}

fn note_for(fstype: &str) -> Option<String> {
    match fstype {
        "lvm2_member" | "lvmPV" => Some("LVM, not supported yet".into()),
        "linux_raid_member" | "raid" => Some("RAID, not supported yet".into()),
        "swap" => Some("swap, left as swap".into()),
        "iso9660" => Some("cdrom, not mounted".into()),
        "" => None,
        _ => None,
    }
}
