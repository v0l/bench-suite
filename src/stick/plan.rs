use crate::machine::{Disk, Os, disk_size};
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub struct Volume {
    pub mount: String,
    pub label: String,
    pub free: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    pub id: String,
    pub device: String,
    pub model: String,
    pub size: u64,
    pub bus: String,
    pub removable: bool,
    pub volumes: Vec<Volume>,
    pub holds: Vec<Hold>,
    pub users: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    System,
    Launcher,
    Home,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Refusal {
    System,
    Launcher,
    Home,
    NotRemovable,
    TooSmall { need: u64, have: u64 },
    InUse(Vec<String>),
}

impl Drive {
    pub fn confirm_words(&self) -> [String; 2] {
        [self.id.clone(), disk_size(self.size)]
    }

    pub fn erase_summary(&self) -> String {
        if self.volumes.is_empty() {
            return "everything on it, which looks empty or unmounted".into();
        }
        let names: Vec<String> = self
            .volumes
            .iter()
            .map(|v| if v.label.is_empty() { v.mount.clone() } else { v.label.clone() })
            .collect();
        format!("everything on it, including {}", names.join(", "))
    }
}

impl Refusal {
    pub fn message(&self, drive: &Drive) -> String {
        match self {
            Refusal::System => format!(
                "{} holds the operating system of this computer, so it is never written.",
                drive.id
            ),
            Refusal::Launcher => format!(
                "{} holds the running bench suite launcher, so it is never written.",
                drive.id
            ),
            Refusal::Home => {
                format!("{} holds your home folder, so it is never written.", drive.id)
            }
            Refusal::NotRemovable => format!(
                "{} is not a removable or USB drive, so it is not offered as a stick.",
                drive.id
            ),
            Refusal::TooSmall { need, have } => format!(
                "{} holds {} and the image needs {}. Use a larger stick.",
                drive.id,
                disk_size(*have),
                disk_size(*need)
            ),
            Refusal::InUse(by) if by.is_empty() => {
                format!("{} is in use. Eject or close whatever is using it first.", drive.id)
            }
            Refusal::InUse(by) => {
                format!("{} is in use by {}. Close it first.", drive.id, by.join(", "))
            }
        }
    }
}

pub fn check(drive: &Drive, need: u64) -> Result<(), Refusal> {
    structural(drive, need)?;
    if !drive.users.is_empty() {
        return Err(Refusal::InUse(drive.users.clone()));
    }
    Ok(())
}

fn structural(drive: &Drive, need: u64) -> Result<(), Refusal> {
    if drive.holds.contains(&Hold::System) {
        return Err(Refusal::System);
    }
    if drive.holds.contains(&Hold::Home) {
        return Err(Refusal::Home);
    }
    if drive.holds.contains(&Hold::Launcher) {
        return Err(Refusal::Launcher);
    }
    if !drive.removable && !drive.bus.eq_ignore_ascii_case("usb") {
        return Err(Refusal::NotRemovable);
    }
    if need > 0 && drive.size < need {
        return Err(Refusal::TooSmall { need, have: drive.size });
    }
    Ok(())
}

pub fn offered(drives: &[Drive], need: u64) -> Vec<&Drive> {
    drives.iter().filter(|d| structural(d, need).is_ok()).collect()
}

pub fn why_none(drives: &[Drive], need: u64) -> String {
    let small = drives.iter().any(|d| {
        matches!(structural(d, need), Err(Refusal::TooSmall { .. })) && d.holds.is_empty()
    });
    if small {
        format!(
            "No USB drive of {} or more found. A smaller stick is hidden because the image would not fit.",
            disk_size(need)
        )
    } else {
        "No USB or removable drive found. Plug the stick in, it appears here by itself.".into()
    }
}

fn norm(p: &str, os: Os) -> String {
    let mut s = p.replace('\\', "/");
    if os == Os::Windows {
        s = s.to_lowercase();
    }
    s
}

pub fn mount_holds(mount: &str, path: &str, os: Os) -> Option<usize> {
    let m = norm(mount, os);
    let p = norm(path, os);
    let m = if m.len() > 1 { m.trim_end_matches('/').to_string() } else { m };
    let hit = p == m || m == "/" || p.starts_with(&format!("{m}/"));
    hit.then_some(m.len())
}

pub struct Protected {
    pub system: Vec<String>,
    pub launcher: Vec<String>,
    pub home: Vec<String>,
}

impl Protected {
    pub fn here() -> Protected {
        let path = |p: Option<std::path::PathBuf>| {
            p.map(|p| std::fs::canonicalize(&p).unwrap_or(p).display().to_string())
        };
        let system = if cfg!(windows) {
            vec![std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into())]
        } else {
            vec!["/".into(), "/boot".into(), "/usr".into(), "/var".into(), "/System".into()]
        };
        let mut launcher: Vec<String> = path(std::env::current_exe().ok()).into_iter().collect();
        launcher.extend(path(Some(crate::stick::fetch::cache())));
        let home: Vec<String> = path(dirs::home_dir()).into_iter().collect();
        Protected { system, launcher, home }
    }
}

pub fn classify(
    disks: &[Disk],
    volumes: &dyn Fn(&str) -> Volume,
    prot: &Protected,
    os: Os,
) -> Vec<Drive> {
    let mut all: Vec<(usize, &str)> = Vec::new();
    for (i, d) in disks.iter().enumerate() {
        for m in &d.mounts {
            all.push((i, m.as_str()));
        }
    }
    let owner = |path: &str| -> Option<usize> {
        all.iter()
            .filter_map(|(i, m)| mount_holds(m, path, os).map(|len| (len, *i)))
            .max_by_key(|(len, _)| *len)
            .map(|(_, i)| i)
    };
    disks
        .iter()
        .enumerate()
        .map(|(i, d)| {
            let mut holds = Vec::new();
            let mut note = |paths: &[String], hold: Hold| {
                if paths.iter().any(|p| owner(p) == Some(i)) && !holds.contains(&hold) {
                    holds.push(hold);
                }
            };
            note(&prot.system, Hold::System);
            note(&prot.launcher, Hold::Launcher);
            note(&prot.home, Hold::Home);
            Drive {
                id: d.name.clone(),
                device: device_path(os, &d.name),
                model: d.model.clone(),
                size: d.size,
                bus: d.bus.clone(),
                removable: d.removable,
                volumes: d.mounts.iter().map(|m| volumes(m)).collect(),
                holds,
                users: Vec::new(),
            }
        })
        .collect()
}

pub fn device_path(os: Os, name: &str) -> String {
    match os {
        Os::Linux => format!("/dev/{name}"),
        Os::Mac => format!("/dev/r{name}"),
        Os::Windows => {
            let n = name.trim_start_matches("disk").trim();
            format!("\\\\.\\PhysicalDrive{n}")
        }
    }
}

pub fn free_space(path: &Path) -> Option<u64> {
    let mut at = path.to_path_buf();
    while !at.exists() {
        at = at.parent()?.to_path_buf();
    }
    free_on(&at)
}

#[cfg(unix)]
fn free_on(at: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(at.as_os_str().as_bytes()).ok()?;
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    (unsafe { libc::statvfs(c.as_ptr(), &mut st) } == 0)
        .then(|| st.f_bavail as u64 * st.f_frsize as u64)
}

#[cfg(windows)]
fn free_on(at: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let wide: Vec<u16> = at.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut avail = 0u64;
    let ok = unsafe {
        GetDiskFreeSpaceExW(wide.as_ptr(), &mut avail, std::ptr::null_mut(), std::ptr::null_mut())
    };
    (ok != 0).then_some(avail)
}

pub fn space_verdict(free: Option<u64>, download_left: u64) -> Result<(), String> {
    match free {
        Some(f) if f < download_left => Err(format!(
            "The download needs {} free in the cache folder and only {} is left.",
            disk_size(download_left),
            disk_size(f)
        )),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1 << 30;

    fn disk(name: &str, size: u64, bus: &str, removable: bool, mounts: &[&str]) -> Disk {
        Disk {
            name: name.into(),
            model: format!("model {name}"),
            size,
            bus: bus.into(),
            removable,
            mounts: mounts.iter().map(|m| m.to_string()).collect(),
        }
    }

    fn vol(mount: &str) -> Volume {
        Volume { mount: mount.into(), label: String::new(), free: None }
    }

    fn prot() -> Protected {
        Protected {
            system: vec!["/".into(), "/boot".into()],
            launcher: vec![
                "/opt/bench/bench-suite".into(),
                "/home/me/.cache/bench-suite/usb".into(),
            ],
            home: vec!["/home/me".into()],
        }
    }

    fn fleet() -> Vec<Drive> {
        let disks = vec![
            disk("nvme0n1", 1000 * GIB, "NVMe", false, &["/", "/boot"]),
            disk("sda", 64 * GIB, "USB", true, &["/run/media/me/PHOTOS"]),
            disk("sdb", 2 * GIB, "USB", true, &[]),
            disk("sdc", 500 * GIB, "USB", true, &["/home", "/home/me"]),
            disk("sdd", 32 * GIB, "USB", true, &["/opt"]),
            disk("sde", 2000 * GIB, "SATA", false, &["/data"]),
            disk("sdf", 16 * GIB, "USB", true, &[]),
        ];
        classify(&disks, &|m| vol(m), &prot(), Os::Linux)
    }

    fn ids(list: &[&Drive]) -> Vec<String> {
        list.iter().map(|d| d.id.clone()).collect()
    }

    #[test]
    fn the_filter_never_offers_the_system_disk_a_smaller_drive_or_the_launchers_drive() {
        let drives = fleet();
        let got = ids(&offered(&drives, 4 * GIB));
        assert_eq!(got, ["sda", "sdf"]);
    }

    #[test]
    fn each_unsafe_drive_is_refused_with_its_reason() {
        let drives = fleet();
        let by_id = |id: &str| drives.iter().find(|d| d.id == id).unwrap();
        let want = [
            ("nvme0n1", "holds the operating system"),
            ("sdc", "holds your home folder"),
            ("sdd", "holds the running bench suite launcher"),
            ("sde", "not a removable or USB drive"),
            ("sdb", "needs 4.3 GB"),
        ];
        for (id, text) in want {
            let d = by_id(id);
            let refusal = check(d, 4 * GIB).unwrap_err();
            let message = refusal.message(d);
            assert!(message.contains(text), "{id}: {message}");
        }
        assert!(check(by_id("sda"), 4 * GIB).is_ok());
    }

    #[test]
    fn a_drive_in_use_is_refused_and_names_the_process() {
        let mut drives = fleet();
        let d = drives.iter_mut().find(|d| d.id == "sda").unwrap();
        d.users = vec!["vlc (pid 4242)".into()];
        let refusal = check(d, 4 * GIB).unwrap_err();
        assert_eq!(refusal, Refusal::InUse(vec!["vlc (pid 4242)".into()]));
        assert!(refusal.message(d).contains("in use by vlc (pid 4242)"));
    }

    #[test]
    fn the_longest_mount_decides_which_drive_holds_a_path() {
        let disks = vec![
            disk("sda", 64 * GIB, "USB", true, &["/mnt/stick"]),
            disk("nvme0n1", 500 * GIB, "NVMe", false, &["/"]),
        ];
        let p = Protected {
            system: vec!["/".into()],
            launcher: vec!["/mnt/stick/tools/bench-suite".into()],
            home: vec!["/home/me".into()],
        };
        let drives = classify(&disks, &|m| vol(m), &p, Os::Linux);
        assert_eq!(drives[0].holds, [Hold::Launcher]);
        assert_eq!(drives[1].holds, [Hold::System, Hold::Home]);
    }

    #[test]
    fn windows_paths_match_by_drive_letter_ignoring_case() {
        assert!(mount_holds("C:", "c:\\Users\\me\\AppData", Os::Windows).is_some());
        assert!(mount_holds("E:", "C:\\Users\\me", Os::Windows).is_none());
        assert!(mount_holds("/mnt/a", "/mnt/ab/x", Os::Linux).is_none());
    }

    #[test]
    fn device_paths_follow_each_platform() {
        assert_eq!(device_path(Os::Linux, "sdb"), "/dev/sdb");
        assert_eq!(device_path(Os::Mac, "disk4"), "/dev/rdisk4");
        assert_eq!(device_path(Os::Windows, "disk 3"), "\\\\.\\PhysicalDrive3");
    }

    #[test]
    fn a_download_that_does_not_fit_is_refused_early() {
        assert!(space_verdict(Some(GIB), 2 * GIB).unwrap_err().contains("only 1.1 GB"));
        assert!(space_verdict(Some(3 * GIB), 2 * GIB).is_ok());
        assert!(space_verdict(None, 2 * GIB).is_ok());
    }

    #[test]
    fn nothing_found_says_why() {
        let drives = fleet();
        assert!(why_none(&drives, 400 * GIB).contains("smaller stick is hidden"));
        assert!(why_none(&[], 4 * GIB).contains("Plug the stick in"));
    }
}
