use super::*;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Default)]
struct World {
    blocks: Vec<Block>,
    calls: Vec<String>,
    busy: BTreeSet<String>,
}

#[derive(Clone, Default)]
struct Fake(Rc<RefCell<World>>);

impl Udisks for Fake {
    fn blocks(&self) -> io::Result<Vec<Block>> {
        Ok(self.0.borrow().blocks.clone())
    }
    fn mount(&self, block: &Block, spec: &MountSpec) -> io::Result<()> {
        let mut w = self.0.borrow_mut();
        w.calls.push(format!("mount {} {} {}", block.uuid, spec.path, spec.options));
        let b = w.blocks.iter_mut().find(|b| b.uuid == block.uuid).unwrap();
        b.mounted = vec![spec.path.clone()];
        b.mounted_ro = spec.options.starts_with("ro");
        Ok(())
    }
    fn unmount(&self, block: &Block) -> io::Result<()> {
        let mut w = self.0.borrow_mut();
        w.calls.push(format!("unmount {}", block.uuid));
        let b = w.blocks.iter_mut().find(|b| b.uuid == block.uuid).unwrap();
        b.mounted.clear();
        Ok(())
    }
    fn unlock(&self, block: &Block, passphrase: &str) -> io::Result<()> {
        self.0.borrow_mut().calls.push(format!("unlock {} {}", block.uuid, passphrase.len()));
        Ok(())
    }
    fn path_busy(&self, path: &str) -> bool {
        self.0.borrow().busy.contains(path)
    }
    fn user_ids(&self) -> (u32, u32) {
        (1000, 1000)
    }
}

fn fs(uuid: &str, label: &str, fstype: &str, device: &str) -> Block {
    Block {
        object: format!("/org/freedesktop/UDisks2/block_devices/{device}"),
        uuid: uuid.into(),
        label: label.into(),
        model: "QEMU HARDDISK".into(),
        size: 1 << 30,
        usage: "filesystem".into(),
        fstype: fstype.into(),
        device: format!("/dev/{device}"),
        ..Block::default()
    }
}

struct Rig {
    world: Fake,
    dir: tempfile::TempDir,
}

impl Rig {
    fn new(blocks: Vec<Block>) -> Self {
        let world = Fake::default();
        world.0.borrow_mut().blocks = blocks;
        Self { world, dir: tempfile::tempdir().unwrap() }
    }
    fn reg(&self) -> PathBuf {
        self.dir.path().join("disks.toml")
    }
    fn engine(&self) -> Engine {
        let mut e = Engine::open(Box::new(self.world.clone()), self.reg()).unwrap();
        e.held = self.dir.path().join("held");
        e
    }
    fn calls(&self) -> Vec<String> {
        std::mem::take(&mut self.world.0.borrow_mut().calls)
    }
    fn swap(&self, blocks: Vec<Block>) {
        self.world.0.borrow_mut().blocks = blocks;
    }
}

fn stick() -> Vec<Block> {
    let mut efi = fs("AAAA-0001", "BENCH_EFI", "vfat", "vda1");
    efi.on_stick = true;
    let mut data = fs("d1", "BENCH_DATA", "ext4", "vda3");
    data.mounted = vec!["/var/lib/bench".into()];
    let mut other_esp = fs("EEEE-0001", "SYSTEM", "vfat", "nvme0n1p1");
    other_esp.part_type = "C12A7328-F81F-11D2-BA4B-00A0C93EC93B".into();
    let swap = Block { usage: "other".into(), ..fs("sw", "", "swap", "nvme0n1p3") };
    vec![efi, data, other_esp, swap]
}

#[test]
fn the_stick_swap_and_other_esps_are_never_listed() {
    let rig = Rig::new(stick());
    assert!(rig.engine().rows().unwrap().is_empty());
    assert!(rig.engine().scan().unwrap().is_empty());
    assert!(rig.engine().mount("d1", None).is_err());
    assert!(rig.engine().mount("EEEE-0001", None).is_err());
    assert!(rig.calls().is_empty());
}

#[test]
fn unknown_disks_are_listed_and_left_alone() {
    let mut blocks = stick();
    blocks.push(fs("e1", "PHOTOS", "ext4", "vdb"));
    let rig = Rig::new(blocks);
    assert!(rig.engine().scan().unwrap().is_empty());
    let rows = rig.engine().rows().unwrap();
    assert_eq!(rows.len(), 1);
    assert!(!rows[0].known && rows[0].supported && rows[0].mountpoint.is_none());
    assert_eq!(rows[0].state(), "not mounted");
    assert!(rig.calls().is_empty());
}

#[test]
fn a_mounted_disk_is_remembered_read_only_and_comes_back_by_uuid_on_another_device() {
    let rig = Rig::new(vec![fs("e1", "PHOTOS", "ext4", "vdb"), fs("x1", "", "exfat", "vdc")]);
    let path = rig.engine().mount("e1", None).unwrap();
    assert_eq!(path, "/media/bench/photos_e1");
    assert_eq!(rig.calls(), vec!["mount e1 /media/bench/photos_e1 ro,nosuid,nodev,noauto,nofail"]);
    let disk = rig.engine().registry.get("e1").cloned().unwrap();
    assert!(disk.auto && !disk.writable);
    assert_eq!(disk.last_seen, today());

    rig.swap(vec![fs("x1", "", "exfat", "vdb"), fs("e1", "PHOTOS", "ext4", "vdc")]);
    let actions = rig.engine().scan().unwrap();
    assert_eq!(actions, vec!["mounted e1 at /media/bench/photos_e1 read-only"]);
    assert_eq!(rig.calls(), vec!["mount e1 /media/bench/photos_e1 ro,nosuid,nodev,noauto,nofail"]);
    assert!(rig.engine().scan().unwrap().is_empty());
}

#[test]
fn allow_writes_remounts_and_is_remembered() {
    let rig = Rig::new(vec![fs("x1", "CARD", "exfat", "vdb")]);
    rig.engine().mount("x1", None).unwrap();
    rig.calls();
    assert_eq!(rig.engine().set_writable("x1", true).unwrap(), "writes allowed");
    assert_eq!(
        rig.calls(),
        vec![
            "unmount x1",
            "mount x1 /media/bench/card_x1 rw,uid=1000,gid=1000,umask=0022,nosuid,nodev,noauto,nofail"
        ]
    );
    let rows = rig.engine().rows().unwrap();
    assert!(rows[0].writable && !rows[0].mounted_ro);
    assert_eq!(rows[0].state(), "mounted at /media/bench/card_x1, writes allowed");
}

#[test]
fn a_dirty_disk_mounts_read_only_without_replaying_its_journal_and_says_why() {
    let mut b = fs("e1", "WIN", "ext4", "vdb");
    b.dirty = true;
    let rig = Rig::new(vec![b]);
    rig.engine().set_writable("e1", true).unwrap();
    rig.engine().scan().unwrap();
    assert_eq!(
        rig.calls(),
        vec!["mount e1 /media/bench/win_e1 ro,noload,nosuid,nodev,noauto,nofail"]
    );
    let rows = rig.engine().rows().unwrap();
    assert_eq!(
        rows[0].state(),
        "mounted read-only at /media/bench/win_e1 because the disk was not shut down cleanly"
    );
}

#[test]
fn ntfs_uses_the_driver_the_backend_names() {
    let rig = Rig::new(vec![fs("n1", "Windows", "ntfs", "vdb")]);
    let mut engine = rig.engine();
    let b = engine.find("n1").unwrap();
    assert_eq!(engine.spec(&b, "/media/bench/w", false).fstype, "ntfs3");
    engine.mount("n1", None).unwrap();
}

#[test]
fn a_path_in_use_by_another_disk_gets_a_suffix_and_it_is_recorded() {
    let rig = Rig::new(vec![fs("a1", "DATA", "ext4", "vdb")]);
    rig.engine().mount("a1", Some("/media/bench/data")).unwrap();
    rig.swap(vec![fs("a1", "DATA", "ext4", "vdb"), fs("b2", "DATA", "ext4", "vdc")]);
    let p = rig.engine().mount("b2", Some("/media/bench/data")).unwrap();
    assert_eq!(p, "/media/bench/data-2");
    assert_eq!(rig.engine().registry.get("b2").unwrap().path, "/media/bench/data-2");

    let rig = Rig::new(vec![fs("c3", "X", "ext4", "vdb")]);
    rig.world.0.borrow_mut().busy.insert("/media/bench/x_c3".into());
    rig.world.0.borrow_mut().busy.insert("/media/bench/x_c3-2".into());
    assert_eq!(rig.engine().mount("c3", None).unwrap(), "/media/bench/x_c3-3");
}

#[test]
fn a_known_disk_whose_path_is_taken_at_boot_moves_and_never_shadows() {
    let rig = Rig::new(vec![fs("a1", "DATA", "ext4", "vdb")]);
    rig.engine().mount("a1", None).unwrap();
    rig.swap(vec![fs("a1", "DATA", "ext4", "vdb")]);
    rig.world.0.borrow_mut().blocks[0].mounted.clear();
    rig.world.0.borrow_mut().busy.insert("/media/bench/data_a1".into());
    rig.calls();
    rig.engine().scan().unwrap();
    assert_eq!(rig.calls(), vec!["mount a1 /media/bench/data_a1-2 ro,nosuid,nodev,noauto,nofail"]);
    assert_eq!(rig.engine().registry.get("a1").unwrap().path, "/media/bench/data_a1-2");
}

#[test]
fn a_missing_disk_keeps_its_entry_and_shows_as_absent() {
    let rig = Rig::new(vec![fs("a1", "DATA", "ext4", "vdb")]);
    rig.engine().mount("a1", None).unwrap();
    rig.swap(vec![fs("z9", "OTHER", "xfs", "vdb")]);
    rig.engine().scan().unwrap();
    let rows = rig.engine().rows().unwrap();
    assert_eq!(rows.len(), 2);
    let gone = rows.iter().find(|r| r.uuid == "a1").unwrap();
    assert!(!gone.present && gone.known);
    assert_eq!(gone.state(), "not in this machine");
    let other = rows.iter().find(|r| r.uuid == "z9").unwrap();
    assert!(!other.known && other.mountpoint.is_none());
    assert!(rig.engine().registry.get("a1").is_some());
}

#[test]
fn auto_off_leaves_a_known_disk_unmounted() {
    let rig = Rig::new(vec![fs("a1", "DATA", "ext4", "vdb")]);
    rig.engine().mount("a1", None).unwrap();
    rig.engine().set_auto("a1", false).unwrap();
    rig.engine().unmount("a1").unwrap();
    rig.calls();
    assert!(rig.engine().scan().unwrap().is_empty());
    assert!(rig.calls().is_empty());
}

#[test]
fn forget_unmounts_and_removes_the_entry_and_the_tools_dir() {
    let rig = Rig::new(vec![fs("a1", "DATA", "ext4", "vdb")]);
    let mut e = rig.engine();
    e.mount("a1", Some("/media/bench/../etc")).unwrap_err();
    e.mount("a1", Some("/etc/x")).unwrap_err();
    e.mount("a1", Some("/mnt/data")).unwrap();
    e.registry.tools_dir = Some("/mnt/data/bench-tools".into());
    e.save().unwrap();
    rig.calls();
    assert_eq!(rig.engine().forget("a1").unwrap(), "/mnt/data");
    assert_eq!(rig.calls(), vec!["unmount a1"]);
    let reg = Registry::load(&rig.reg()).unwrap();
    assert!(reg.disks.is_empty() && reg.tools_dir.is_none());
}

#[test]
fn lvm_raid_and_unknown_filesystems_are_listed_as_not_supported() {
    let lvm = Block { usage: "raid".into(), ..fs("l1", "", "LVM2_member", "vdb") };
    let raid = Block { usage: "raid".into(), ..fs("r1", "", "linux_raid_member", "vdc") };
    let zfs = fs("z1", "tank", "zfs_member", "vdd");
    let rig = Rig::new(vec![lvm, raid, zfs]);
    let rows = rig.engine().rows().unwrap();
    let states: Vec<String> = rows.iter().map(Row::state).collect();
    assert!(states.contains(&"LVM, not supported yet".to_string()));
    assert!(states.contains(&"RAID, not supported yet".to_string()));
    assert!(states.contains(&"zfs_member, not supported yet".to_string()));
    assert!(rows.iter().all(|r| !r.supported));
    assert!(rig.engine().mount("l1", None).is_err());
    assert!(rig.calls().is_empty());
}

#[test]
fn a_luks_volume_is_listed_locked_and_its_cleartext_is_what_mounts() {
    let luks = Block { usage: "crypto".into(), ..fs("k1", "", "crypto_LUKS", "vdb") };
    let rig = Rig::new(vec![luks.clone()]);
    let rows = rig.engine().rows().unwrap();
    assert!(rows[0].locked);
    assert!(rig.engine().mount("k1", None).is_err());
    rig.engine().unlock("k1", "hunter2").unwrap();
    assert_eq!(rig.calls(), vec!["unlock k1 7"]);
    let unlocked = Block { unlocked: true, ..luks };
    let inner = fs("c1", "SECRET", "ext4", "dm-0");
    rig.swap(vec![unlocked, inner]);
    let rows = rig.engine().rows().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].uuid, "c1");
    assert!(!std::fs::read_to_string(rig.reg()).unwrap_or_default().contains("hunter2"));
}

#[test]
fn the_tools_folder_needs_a_writable_mount() {
    let rig = Rig::new(vec![fs("a1", "DATA", "ext4", "vdb")]);
    let dir = rig.dir.path().join("mnt");
    let mount_at = dir.to_string_lossy().into_owned();
    rig.engine().set_tools(Some("a1")).unwrap_err();
    rig.world.0.borrow_mut().blocks[0].mounted = vec![mount_at.clone()];
    rig.world.0.borrow_mut().blocks[0].mounted_ro = true;
    rig.engine().set_tools(Some("a1")).unwrap_err();
    rig.world.0.borrow_mut().blocks[0].mounted_ro = false;
    let mut e = rig.engine();
    e.registry.upsert(Disk {
        uuid: "a1".into(),
        label: "DATA".into(),
        fstype: "ext4".into(),
        path: mount_at.clone(),
        writable: true,
        auto: true,
        last_seen: today(),
    });
    e.save().unwrap();
    let set = e.set_tools(Some("a1")).unwrap().unwrap();
    drop(e);
    assert_eq!(set, format!("{mount_at}/bench-tools"));
    assert!(Path::new(&set).is_dir());
    assert!(rig.engine().rows().unwrap()[0].tools);
    assert_eq!(rig.engine().set_tools(None).unwrap(), None);
}

#[test]
fn a_writable_disk_whose_top_folder_is_not_ours_says_so() {
    let b = Block { top_not_ours: true, ..fs("s1", "SPARE", "ext4", "vdb") };
    let rig = Rig::new(vec![b]);
    rig.engine().set_writable("s1", true).unwrap();
    rig.engine().mount("s1", None).unwrap();
    let rows = rig.engine().rows().unwrap();
    assert!(rows[0].state().contains("top folder belongs to another user"), "{}", rows[0].state());
    rig.engine().set_writable("s1", false).unwrap();
    assert_eq!(
        rig.engine().rows().unwrap()[0].state(),
        "mounted read-only at /media/bench/spare_s1"
    );
}

#[test]
fn an_unmounted_auto_disk_stays_unmounted_when_udisks_rescans() {
    let rig = Rig::new(vec![fs("a1", "DATA", "ext4", "vdb")]);
    rig.engine().mount("a1", None).unwrap();
    rig.engine().unmount("a1").unwrap();
    rig.calls();
    assert!(rig.engine().scan().unwrap().is_empty());
    assert!(rig.calls().is_empty());
    assert!(rig.engine().rows().unwrap()[0].known);
    rig.engine().mount("a1", None).unwrap();
    rig.engine().unmount("a1").unwrap();
    rig.engine().mount("a1", None).unwrap();
    assert!(rig.engine().registry.get("a1").unwrap().auto);
    rig.engine().unmount("a1").unwrap();
    rig.swap(vec![]);
    rig.engine().scan().unwrap();
    rig.swap(vec![fs("a1", "DATA", "ext4", "vdc")]);
    rig.calls();
    rig.engine().scan().unwrap();
    assert_eq!(rig.calls(), vec!["mount a1 /media/bench/data_a1 ro,nosuid,nodev,noauto,nofail"]);
}

#[test]
fn changing_the_path_of_a_mounted_disk_moves_the_mount() {
    let rig = Rig::new(vec![fs("a1", "DATA", "ext4", "vdb")]);
    rig.engine().mount("a1", None).unwrap();
    rig.calls();
    assert_eq!(
        rig.engine().set_path("a1", "/media/bench/archive").unwrap(),
        "/media/bench/archive"
    );
    assert_eq!(
        rig.calls(),
        vec!["unmount a1", "mount a1 /media/bench/archive ro,nosuid,nodev,noauto,nofail"]
    );
}
