use crate::engine::{Block, MountSpec, Udisks};
use crate::probe;
use std::collections::HashMap;
use std::io;
use std::os::unix::fs::MetadataExt;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

const DEST: &str = "org.freedesktop.UDisks2";
const ROOT: &str = "/org/freedesktop/UDisks2";
const BLOCK: &str = "org.freedesktop.UDisks2.Block";
const FILESYSTEM: &str = "org.freedesktop.UDisks2.Filesystem";
const PARTITION: &str = "org.freedesktop.UDisks2.Partition";
const ENCRYPTED: &str = "org.freedesktop.UDisks2.Encrypted";
const DRIVE: &str = "org.freedesktop.UDisks2.Drive";
pub const DIRTY_KEY: &str = "BENCH_DISKS_DIRTY";

const O_EXCL: i32 = 0o200;

pub fn block_object(device: &str) -> String {
    let name = device.rsplit('/').next().unwrap_or(device);
    format!("{ROOT}/block_devices/{name}")
}

type Props = HashMap<String, OwnedValue>;
type Objects = HashMap<OwnedObjectPath, HashMap<String, Props>>;
type ConfigItem = (String, HashMap<String, OwnedValue>);

pub struct Udisks2 {
    conn: Connection,
}

fn err(e: impl std::fmt::Display) -> io::Error {
    let text = e.to_string();
    let text = text.split_once(": ").map_or(text.as_str(), |(_, rest)| rest).to_string();
    io::Error::other(text)
}

fn text(props: &Props, key: &str) -> String {
    props.get(key).and_then(|v| <&str>::try_from(&**v).ok()).unwrap_or_default().to_string()
}

fn path(props: &Props, key: &str) -> String {
    props
        .get(key)
        .and_then(|v| v.try_clone().ok())
        .and_then(|v| OwnedObjectPath::try_from(v).ok())
        .map(|p| p.to_string())
        .unwrap_or_else(|| "/".into())
}

fn number(props: &Props, key: &str) -> u64 {
    props.get(key).and_then(|v| u64::try_from(&**v).ok()).unwrap_or(0)
}

fn bytes(v: &OwnedValue) -> String {
    let raw: Vec<u8> =
        v.try_clone().ok().and_then(|v| Vec::<u8>::try_from(v).ok()).unwrap_or_default();
    String::from_utf8_lossy(raw.split(|b| *b == 0).next().unwrap_or_default()).into_owned()
}

fn byte_list(props: &Props, key: &str) -> Vec<String> {
    props
        .get(key)
        .and_then(|v| v.try_clone().ok())
        .and_then(|v| Vec::<Vec<u8>>::try_from(v).ok())
        .unwrap_or_default()
        .into_iter()
        .map(|raw| {
            String::from_utf8_lossy(raw.split(|b| *b == 0).next().unwrap_or_default()).into_owned()
        })
        .collect()
}

fn nul(s: &str) -> Value<'static> {
    let mut v = s.as_bytes().to_vec();
    v.push(0);
    Value::from(v)
}

pub fn udev_dirty(devnum: u64) -> bool {
    let major = ((devnum >> 8) & 0xfff) | ((devnum >> 32) & !0xfff);
    let minor = (devnum & 0xff) | ((devnum >> 12) & !0xff);
    std::fs::read_to_string(format!("/run/udev/data/b{major}:{minor}"))
        .is_ok_and(|t| t.lines().any(|l| l == format!("E:{DIRTY_KEY}=1")))
}

pub fn blocks_from(objects: &Objects, mounts: &[probe::MountInfo]) -> Vec<Block> {
    let mut stick_tables = Vec::new();
    for ifaces in objects.values() {
        let (Some(block), Some(part)) = (ifaces.get(BLOCK), ifaces.get(PARTITION)) else {
            continue;
        };
        if text(block, "IdLabel") == "BENCH_DATA" || text(part, "Name") == "BENCH_DATA" {
            stick_tables.push(path(part, "Table"));
        }
    }
    let mut out = Vec::new();
    for (object, ifaces) in objects {
        let Some(block) = ifaces.get(BLOCK) else { continue };
        let object = object.to_string();
        let part = ifaces.get(PARTITION);
        let table = part.map(|p| path(p, "Table")).unwrap_or_default();
        let on_stick = stick_tables.iter().any(|t| *t == table || *t == object);
        let drive = objects
            .iter()
            .find(|(p, _)| p.as_str() == path(block, "Drive"))
            .and_then(|(_, i)| i.get(DRIVE));
        let model = drive
            .map(|d| format!("{} {}", text(d, "Vendor"), text(d, "Model")).trim().to_string())
            .unwrap_or_default();
        let mounted =
            ifaces.get(FILESYSTEM).map(|f| byte_list(f, "MountPoints")).unwrap_or_default();
        let mounted_ro = mounted.first().is_some_and(|m| {
            mounts.iter().rev().find(|x| &x.target == m).is_some_and(|x| x.read_only)
        });
        let unlocked = ifaces.get(ENCRYPTED).is_some_and(|e| path(e, "CleartextDevice") != "/");
        let device = props_device(block);
        let (uid, _) = own_ids();
        let top_not_ours = mounted.first().is_some_and(|m| {
            std::fs::metadata(m).is_ok_and(|md| md.uid() != uid && md.mode() & 0o002 == 0)
        });
        let dirty = (mounted.is_empty() || mounted_ro) && udev_dirty(number(block, "DeviceNumber"));
        out.push(Block {
            object,
            uuid: text(block, "IdUUID"),
            label: text(block, "IdLabel"),
            model,
            size: number(block, "Size"),
            usage: text(block, "IdUsage"),
            fstype: text(block, "IdType"),
            part_type: part.map(|p| text(p, "Type")).unwrap_or_default(),
            device,
            mounted,
            mounted_ro,
            dirty,
            on_stick,
            unlocked,
            top_not_ours,
        });
    }
    out.sort_by(|a, b| a.device.cmp(&b.device));
    out
}

fn props_device(block: &Props) -> String {
    block.get("PreferredDevice").or_else(|| block.get("Device")).map(bytes).unwrap_or_default()
}

impl Udisks2 {
    pub fn connect() -> io::Result<Self> {
        Ok(Self { conn: Connection::system().map_err(err)? })
    }

    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    fn proxy(&self, object: &str, iface: &'static str) -> io::Result<Proxy<'_>> {
        Proxy::new(&self.conn, DEST, object.to_string(), iface).map_err(err)
    }

    pub fn unmount_device(&self, device: &str) -> io::Result<()> {
        let fs = self.proxy(&block_object(device), FILESYSTEM)?;
        let options: HashMap<&str, Value> = HashMap::new();
        fs.call_method("Unmount", &(options,)).map(|_| ()).map_err(err)
    }

    pub fn open_for_write(&self, device: &str) -> io::Result<std::fs::File> {
        let block = self.proxy(&block_object(device), BLOCK)?;
        let options: HashMap<&str, Value> = HashMap::from([("flags", Value::from(O_EXCL))]);
        let fd: zbus::zvariant::OwnedFd =
            block.call("OpenDevice", &("rw", options)).map_err(err)?;
        Ok(std::fs::File::from(std::os::fd::OwnedFd::from(fd)))
    }

    fn quiet() -> HashMap<&'static str, Value<'static>> {
        HashMap::from([("auth.no_user_interaction", Value::from(true))])
    }

    fn drop_fstab(&self, object: &str) -> io::Result<()> {
        let block = self.proxy(object, BLOCK)?;
        let items: Vec<ConfigItem> = block.get_property("Configuration").map_err(err)?;
        for item in items.into_iter().filter(|(kind, _)| kind == "fstab") {
            block.call_method("RemoveConfigurationItem", &(item, Self::quiet())).map_err(err)?;
        }
        Ok(())
    }
}

impl Udisks for Udisks2 {
    fn blocks(&self) -> io::Result<Vec<Block>> {
        let om = self.proxy(ROOT, "org.freedesktop.DBus.ObjectManager")?;
        let objects: Objects = om.call("GetManagedObjects", &()).map_err(err)?;
        Ok(blocks_from(&objects, &probe::mounts()))
    }

    fn mount(&self, block: &Block, spec: &MountSpec) -> io::Result<()> {
        self.drop_fstab(&block.object)?;
        let entry: HashMap<&str, Value> = HashMap::from([
            ("fsname", nul(&format!("UUID={}", block.uuid))),
            ("dir", nul(&spec.path)),
            ("type", nul(&spec.fstype)),
            ("opts", nul(&spec.options)),
            ("freq", Value::from(0i32)),
            ("passno", Value::from(0i32)),
        ]);
        let b = self.proxy(&block.object, BLOCK)?;
        b.call_method("AddConfigurationItem", &(("fstab", entry), Self::quiet())).map_err(err)?;
        let seen = |b: &Proxy<'_>| {
            let items: Vec<ConfigItem> = b.get_property("Configuration").unwrap_or_default();
            items.iter().any(|(kind, _)| kind == "fstab")
        };
        for _ in 0..30 {
            if seen(&b) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let fs = self.proxy(&block.object, FILESYSTEM)?;
        let mounted: Result<String, _> = fs.call("Mount", &(Self::quiet(),));
        match mounted {
            Ok(at) if at == spec.path => Ok(()),
            Ok(at) => {
                let _ = fs.call_method("Unmount", &(Self::quiet(),));
                let _ = self.drop_fstab(&block.object);
                Err(io::Error::other(format!("udisks mounted it at {at}, not {}", spec.path)))
            }
            Err(e) => {
                let _ = self.drop_fstab(&block.object);
                Err(err(e))
            }
        }
    }

    fn unmount(&self, block: &Block) -> io::Result<()> {
        let fs = self.proxy(&block.object, FILESYSTEM)?;
        fs.call_method("Unmount", &(Self::quiet(),)).map_err(err)?;
        self.drop_fstab(&block.object)
    }

    fn unlock(&self, block: &Block, passphrase: &str) -> io::Result<()> {
        let enc = self.proxy(&block.object, ENCRYPTED)?;
        let options: HashMap<&str, Value> = HashMap::from([
            ("auth.no_user_interaction", Value::from(true)),
            ("read-only", Value::from(true)),
        ]);
        let _: OwnedObjectPath = enc.call("Unlock", &(passphrase, options)).map_err(err)?;
        Ok(())
    }

    fn path_busy(&self, path: &str) -> bool {
        let mounted = probe::mounts().iter().any(|m| m.target == path);
        let full = std::fs::read_dir(path).is_ok_and(|mut d| d.next().is_some());
        let not_dir = std::path::Path::new(path).exists() && !std::path::Path::new(path).is_dir();
        mounted || full || not_dir
    }

    fn user_ids(&self) -> (u32, u32) {
        own_ids()
    }

    fn ntfs_driver(&self) -> String {
        ntfs_driver()
    }
}

fn own_ids() -> (u32, u32) {
    std::fs::metadata("/proc/self").map(|m| (m.uid(), m.gid())).unwrap_or((1000, 1000))
}

pub fn ntfs_driver() -> String {
    let release = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    let in_kernel = std::fs::read_to_string("/proc/filesystems")
        .is_ok_and(|t| t.lines().any(|l| l.split_whitespace().last() == Some("ntfs3")));
    let module = std::path::Path::new("/lib/modules").join(release.trim()).join("kernel/fs/ntfs3");
    if in_kernel || module.exists() || !std::path::Path::new("/usr/sbin/mount.ntfs-3g").exists() {
        "ntfs3".into()
    } else {
        "ntfs-3g".into()
    }
}
