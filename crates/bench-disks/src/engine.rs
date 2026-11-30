use crate::model::{
    DEFAULT_MEDIA, Disk, Registry, Row, TOOLS_FOLDER, clean_path, default_path, remove_empty_dir,
    short_uuid, today,
};
use std::collections::BTreeSet;
use std::fmt;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

pub const STICK_LABELS: [&str; 3] = ["BENCH_EFI", "BENCH_ROOT_A", "BENCH_DATA"];
pub const SUPPORTED: [&str; 9] =
    ["ext2", "ext3", "ext4", "xfs", "btrfs", "f2fs", "vfat", "exfat", "ntfs"];
pub const ALLOWED_ROOTS: [&str; 3] = ["/media/", "/mnt/", "/home/bench/"];
const ESP_TYPES: [&str; 2] = ["c12a7328-f81f-11d2-ba4b-00a0c93ec93b", "0xef"];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Block {
    pub object: String,
    pub uuid: String,
    pub label: String,
    pub model: String,
    pub size: u64,
    pub usage: String,
    pub fstype: String,
    pub part_type: String,
    pub device: String,
    pub mounted: Vec<String>,
    pub mounted_ro: bool,
    pub dirty: bool,
    pub on_stick: bool,
    pub unlocked: bool,
    pub top_not_ours: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MountSpec {
    pub path: String,
    pub fstype: String,
    pub options: String,
}

pub trait Udisks {
    fn blocks(&self) -> io::Result<Vec<Block>>;
    fn mount(&self, block: &Block, spec: &MountSpec) -> io::Result<()>;
    fn unmount(&self, block: &Block) -> io::Result<()>;
    fn unlock(&self, block: &Block, passphrase: &str) -> io::Result<()>;
    fn path_busy(&self, path: &str) -> bool;
    fn user_ids(&self) -> (u32, u32);
    fn ntfs_driver(&self) -> String {
        "ntfs3".into()
    }
}

#[derive(Debug)]
pub struct EngineError(pub String);

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for EngineError {}

impl From<io::Error> for EngineError {
    fn from(e: io::Error) -> Self {
        Self(e.to_string())
    }
}

fn fail<T>(msg: impl Into<String>) -> Result<T, EngineError> {
    Err(EngineError(msg.into()))
}

pub struct Engine {
    pub registry: Registry,
    pub path: PathBuf,
    pub backend: Box<dyn Udisks>,
    pub held: PathBuf,
}

pub fn held_path() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir());
    dir.join("bench-disks-held")
}

fn read_held(path: &Path) -> BTreeSet<String> {
    std::fs::read_to_string(path)
        .map(|t| t.lines().filter(|l| !l.is_empty()).map(str::to_string).collect())
        .unwrap_or_default()
}

fn write_held(path: &Path, held: &BTreeSet<String>) -> io::Result<()> {
    let text: String = held.iter().map(|u| format!("{u}\n")).collect();
    crate::model::atomic_write(path, text.as_bytes())
}

pub fn hidden(b: &Block) -> bool {
    b.on_stick
        || STICK_LABELS.contains(&b.label.as_str())
        || ESP_TYPES.contains(&b.part_type.to_lowercase().as_str())
        || b.fstype == "swap"
        || b.usage.is_empty()
        || b.uuid.is_empty()
        || (b.usage == "crypto" && b.unlocked)
}

pub fn note_for(b: &Block) -> Option<String> {
    match (b.usage.as_str(), b.fstype.as_str()) {
        (_, "LVM2_member") => Some("LVM, not supported yet".into()),
        (_, "linux_raid_member") | ("raid", _) => Some("RAID, not supported yet".into()),
        ("crypto", "crypto_LUKS") => None,
        ("crypto", t) => Some(format!("{t} encryption, not supported yet")),
        ("filesystem", t) if !SUPPORTED.contains(&t) => Some(format!("{t}, not supported yet")),
        ("filesystem", _) => None,
        (_, "") => Some("no filesystem this can read".into()),
        (_, t) => Some(format!("{t}, not supported yet")),
    }
}

pub fn allowed_path(path: &str) -> bool {
    ALLOWED_ROOTS.iter().any(|root| path.starts_with(root) && path.len() > root.len())
}

impl Engine {
    pub fn open(backend: Box<dyn Udisks>, path: PathBuf) -> Result<Self, EngineError> {
        let registry = Registry::load(&path)?;
        Ok(Self { registry, path, backend, held: held_path() })
    }

    fn hold(&self, uuid: &str, on: bool) -> Result<(), EngineError> {
        let mut held = read_held(&self.held);
        let changed = if on { held.insert(uuid.to_string()) } else { held.remove(uuid) };
        if changed {
            write_held(&self.held, &held)?;
        }
        Ok(())
    }

    fn begin(&mut self) -> Result<Option<File>, EngineError> {
        let lock = lock_file(&self.path).ok();
        self.registry = Registry::load(&self.path)?;
        Ok(lock)
    }

    fn save(&self) -> Result<(), EngineError> {
        self.registry.save(&self.path).map_err(EngineError::from)
    }

    fn spec(&self, b: &Block, path: &str, writable: bool) -> MountSpec {
        let ro = !writable || b.dirty;
        let (uid, gid) = self.backend.user_ids();
        let mut opts = vec![if ro { "ro" } else { "rw" }.to_string()];
        let mut fstype = b.fstype.clone();
        match b.fstype.as_str() {
            "ext2" | "ext3" | "ext4" if b.dirty => opts.push("noload".into()),
            "xfs" if b.dirty => opts.push("norecovery".into()),
            "btrfs" if b.dirty => opts.push("rescue=nologreplay".into()),
            "vfat" | "exfat" => opts.push(format!("uid={uid},gid={gid},umask=0022")),
            "ntfs" => {
                fstype = self.backend.ntfs_driver();
                opts.push(format!("uid={uid},gid={gid},umask=0022"));
            }
            _ => {}
        }
        opts.extend(["nosuid", "nodev", "noauto", "nofail"].map(String::from));
        MountSpec { path: path.to_string(), fstype, options: opts.join(",") }
    }

    fn taken(&self, blocks: &[Block], uuid: &str) -> BTreeSet<String> {
        let mut used: BTreeSet<String> = blocks
            .iter()
            .filter(|b| b.uuid != uuid)
            .flat_map(|b| b.mounted.iter().cloned())
            .collect();
        used.extend(self.registry.disks.iter().filter(|d| d.uuid != uuid).map(|d| d.path.clone()));
        used
    }

    fn free_path(&self, wanted: &str, blocks: &[Block], uuid: &str) -> String {
        let taken = self.taken(blocks, uuid);
        let busy = |p: &str| taken.contains(p) || self.backend.path_busy(p);
        if !busy(wanted) {
            return wanted.to_string();
        }
        (2..).map(|n| format!("{wanted}-{n}")).find(|p| !busy(p)).expect("an unused suffix")
    }

    fn find(&self, uuid: &str) -> Result<Block, EngineError> {
        let blocks = self.backend.blocks()?;
        match blocks.into_iter().find(|b| b.uuid == uuid && !hidden(b)) {
            Some(b) => Ok(b),
            None => fail(format!("{} is not in this machine", short_uuid(uuid))),
        }
    }

    fn mount_block(
        &mut self,
        b: &Block,
        blocks: &[Block],
        wanted: &str,
        writable: bool,
    ) -> Result<String, EngineError> {
        let path = self.free_path(wanted, blocks, &b.uuid);
        let spec = self.spec(b, &path, writable);
        self.backend.mount(b, &spec)?;
        Ok(path)
    }

    fn remember(&mut self, b: &Block, path: String, writable: bool) {
        let auto = self.registry.get(&b.uuid).is_none_or(|d| d.auto);
        self.registry.upsert(Disk {
            uuid: b.uuid.clone(),
            label: b.label.clone(),
            fstype: b.fstype.clone(),
            path,
            writable,
            auto,
            last_seen: today(),
        });
    }

    pub fn scan(&mut self) -> Result<Vec<String>, EngineError> {
        let _lock = self.begin()?;
        let blocks = self.backend.blocks()?;
        let mut actions = Vec::new();
        let mut changed = false;
        let held = read_held(&self.held);
        for b in blocks.iter().filter(|b| !hidden(b)) {
            let Some(disk) = self.registry.get(&b.uuid).cloned() else { continue };
            if disk.label != b.label || disk.fstype != b.fstype || disk.last_seen != today() {
                let entry = self.registry.get_mut(&b.uuid).expect("known");
                entry.label = b.label.clone();
                entry.fstype = b.fstype.clone();
                entry.last_seen = today();
                changed = true;
            }
            if !disk.auto
                || held.contains(&b.uuid)
                || !b.mounted.is_empty()
                || note_for(b).is_some()
                || b.usage != "filesystem"
            {
                continue;
            }
            let current: Vec<Block> = self.backend.blocks()?;
            match self.mount_block(b, &current, &disk.path, disk.writable) {
                Ok(path) => {
                    if path != disk.path {
                        self.registry.get_mut(&b.uuid).expect("known").path = path.clone();
                        changed = true;
                    }
                    let how = if !disk.writable || b.dirty { "read-only" } else { "for writing" };
                    actions.push(format!("mounted {} at {path} {how}", short_uuid(&b.uuid)));
                }
                Err(e) => actions.push(format!("could not mount {}: {e}", short_uuid(&b.uuid))),
            }
        }
        let present: BTreeSet<&str> = blocks.iter().map(|b| b.uuid.as_str()).collect();
        let still: BTreeSet<String> =
            held.iter().filter(|u| present.contains(u.as_str())).cloned().collect();
        if still != held {
            write_held(&self.held, &still)?;
        }
        for disk in &self.registry.disks {
            if !present.contains(disk.uuid.as_str())
                && disk.path.starts_with(DEFAULT_MEDIA)
                && !self.backend.path_busy(&disk.path)
                && remove_empty_dir(&disk.path)
            {
                actions.push(format!("removed the empty folder {}", disk.path));
            }
        }
        if changed {
            self.save()?;
        }
        Ok(actions)
    }

    pub fn rows(&self) -> Result<Vec<Row>, EngineError> {
        let blocks = self.backend.blocks()?;
        let tools = self.registry.tools_uuid().map(str::to_string);
        let mut rows: Vec<Row> = blocks
            .iter()
            .filter(|b| !hidden(b))
            .map(|b| {
                let disk = self.registry.get(&b.uuid);
                Row {
                    uuid: b.uuid.clone(),
                    object: b.object.clone(),
                    label: b.label.clone(),
                    model: b.model.clone(),
                    size: b.size,
                    fstype: b.fstype.clone(),
                    device: b.device.clone(),
                    supported: b.usage == "filesystem" && note_for(b).is_none(),
                    present: true,
                    note: note_for(b),
                    known: disk.is_some(),
                    auto: disk.is_some_and(|d| d.auto),
                    writable: disk.is_some_and(|d| d.writable),
                    locked: b.usage == "crypto" && !b.unlocked,
                    path: disk.map(|d| d.path.clone()),
                    mountpoint: b.mounted.first().cloned(),
                    mounted_ro: b.mounted_ro,
                    top_not_ours: b.top_not_ours && !b.mounted_ro,
                    dirty: b.dirty,
                    tools: tools.as_deref() == Some(b.uuid.as_str()),
                }
            })
            .collect();
        let present: BTreeSet<&str> = blocks.iter().map(|b| b.uuid.as_str()).collect();
        rows.extend(self.registry.disks.iter().filter(|d| !present.contains(d.uuid.as_str())).map(
            |d| Row {
                uuid: d.uuid.clone(),
                label: d.label.clone(),
                fstype: d.fstype.clone(),
                supported: SUPPORTED.contains(&d.fstype.as_str()),
                known: true,
                auto: d.auto,
                writable: d.writable,
                path: Some(d.path.clone()),
                tools: tools.as_deref() == Some(d.uuid.as_str()),
                ..Row::default()
            },
        ));
        rows.sort_by_key(|r| (!r.present, r.name().to_lowercase(), r.uuid.clone()));
        Ok(rows)
    }

    pub fn mount(&mut self, uuid: &str, path: Option<&str>) -> Result<String, EngineError> {
        let _lock = self.begin()?;
        let b = self.find(uuid)?;
        if let Some(note) = note_for(&b) {
            return fail(note);
        }
        if b.usage == "crypto" {
            return fail("unlock it first");
        }
        if let Some(m) = b.mounted.first() {
            return fail(format!("already mounted at {m}"));
        }
        let known = self.registry.get(uuid).cloned();
        let wanted = match path {
            Some(p) => checked_path(p)?,
            None => known
                .as_ref()
                .map(|d| d.path.clone())
                .filter(|p| !p.is_empty())
                .unwrap_or_else(|| default_path(&b.uuid, &b.label, &b.fstype)),
        };
        let writable = known.as_ref().is_some_and(|d| d.writable);
        let blocks = self.backend.blocks()?;
        let path = self.mount_block(&b, &blocks, &wanted, writable)?;
        self.remember(&b, path.clone(), writable);
        if let Some(d) = self.registry.get_mut(uuid) {
            d.auto = true;
        }
        self.save()?;
        self.hold(uuid, false)?;
        Ok(path)
    }

    pub fn unmount(&mut self, uuid: &str) -> Result<String, EngineError> {
        let _lock = self.begin()?;
        let b = self.find(uuid)?;
        let Some(m) = b.mounted.first().cloned() else {
            return fail("not mounted");
        };
        self.hold(uuid, true)?;
        self.backend.unmount(&b)?;
        if m.starts_with(DEFAULT_MEDIA) {
            remove_empty_dir(&m);
        }
        Ok(m)
    }

    pub fn set_writable(&mut self, uuid: &str, writable: bool) -> Result<String, EngineError> {
        let _lock = self.begin()?;
        let b = self.find(uuid)?;
        if note_for(&b).is_some() || b.usage != "filesystem" {
            return fail("this disk cannot be mounted");
        }
        let path = self
            .registry
            .get(uuid)
            .map(|d| d.path.clone())
            .unwrap_or_else(|| default_path(&b.uuid, &b.label, &b.fstype));
        let path = match b.mounted.first().cloned() {
            Some(m) => {
                self.backend.unmount(&b)?;
                let blocks = self.backend.blocks()?;
                let wanted = if self.registry.get(uuid).is_some() { path } else { m };
                self.mount_block(&b, &blocks, &wanted, writable)?
            }
            None => path,
        };
        self.remember(&b, path, writable);
        self.save()?;
        Ok(if b.dirty && writable {
            "writes are allowed once the disk is shut down cleanly in its own system".into()
        } else if writable {
            "writes allowed".into()
        } else {
            "read-only".into()
        })
    }

    pub fn set_path(&mut self, uuid: &str, path: &str) -> Result<String, EngineError> {
        let wanted = checked_path(path)?;
        let _lock = self.begin()?;
        let b = self.find(uuid).ok();
        let Some(disk) = self.registry.get(uuid).cloned() else {
            return fail("mount it once before choosing its folder");
        };
        let blocks = self.backend.blocks()?;
        let path = match b.as_ref().filter(|b| !b.mounted.is_empty()) {
            Some(b) => {
                self.backend.unmount(b)?;
                let old = b.mounted[0].clone();
                if old.starts_with(DEFAULT_MEDIA) {
                    remove_empty_dir(&old);
                }
                let blocks = self.backend.blocks()?;
                self.mount_block(b, &blocks, &wanted, disk.writable)?
            }
            None => self.free_path(&wanted, &blocks, uuid),
        };
        self.registry.get_mut(uuid).expect("known").path = path.clone();
        self.save()?;
        Ok(path)
    }

    pub fn set_auto(&mut self, uuid: &str, auto: bool) -> Result<(), EngineError> {
        let _lock = self.begin()?;
        let Some(d) = self.registry.get_mut(uuid) else {
            return fail("not remembered");
        };
        d.auto = auto;
        self.save()
    }

    pub fn forget(&mut self, uuid: &str) -> Result<String, EngineError> {
        let _lock = self.begin()?;
        if self.registry.get(uuid).is_none() {
            return fail("not remembered");
        }
        if let Ok(b) = self.find(uuid)
            && !b.mounted.is_empty()
        {
            self.backend.unmount(&b)?;
        }
        let disk = self.registry.remove(uuid).expect("known");
        if self.registry.tools_dir.as_deref().is_some_and(|t| Path::new(t).starts_with(&disk.path))
        {
            self.registry.tools_dir = None;
        }
        self.save()?;
        if disk.path.starts_with(DEFAULT_MEDIA) {
            remove_empty_dir(&disk.path);
        }
        Ok(disk.path)
    }

    pub fn unlock(&mut self, uuid: &str, passphrase: &str) -> Result<(), EngineError> {
        let b = self.find(uuid)?;
        if b.usage != "crypto" {
            return fail("this disk is not encrypted");
        }
        self.backend.unlock(&b, passphrase)?;
        Ok(())
    }

    pub fn set_tools(&mut self, uuid: Option<&str>) -> Result<Option<String>, EngineError> {
        let _lock = self.begin()?;
        let dir = match uuid {
            None => None,
            Some(uuid) => {
                let b = self.find(uuid)?;
                let Some(m) = b.mounted.first() else {
                    return fail("mount it first");
                };
                if b.mounted_ro {
                    return fail("allow writes on it first");
                }
                let dir = Path::new(m).join(TOOLS_FOLDER);
                std::fs::create_dir_all(&dir)?;
                Some(dir.to_string_lossy().into_owned())
            }
        };
        self.registry.tools_dir = dir.clone();
        self.save()?;
        Ok(dir)
    }
}

fn checked_path(p: &str) -> Result<String, EngineError> {
    match clean_path(p) {
        Some(p) if allowed_path(&p) => Ok(p),
        _ => fail(format!(
            "pick a folder under {}",
            ALLOWED_ROOTS.map(|r| r.trim_end_matches('/')).join(", ")
        )),
    }
}

fn lock_file(registry: &Path) -> io::Result<File> {
    let target = std::fs::read_link(registry)
        .map(|l| registry.parent().unwrap_or(Path::new("/")).join(l))
        .unwrap_or_else(|_| registry.to_path_buf());
    let dir = target.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let f =
        File::options().create(true).truncate(false).write(true).open(dir.join(".disks.lock"))?;
    f.lock()?;
    Ok(f)
}

#[cfg(test)]
mod tests;
