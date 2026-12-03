use super::fetch;
use super::plan::{Drive, Protected, Volume, classify, device_path, free_space};
use super::writer::{self, Phase, Verified, WriteError};
use crate::machine::{Live, Os, Source, facts};
use std::fs::File;
use std::path::Path;

pub const HELPER_FLAG: &str = "--write-stick";

pub const PHONE_NOTE: &str =
    "Phones and tablets cannot write to drives. Download the image and write it from a computer.";

pub fn cannot_write_here() -> Option<&'static str> {
    cfg!(target_os = "android").then_some(PHONE_NOTE)
}

pub fn privilege_note() -> &'static str {
    if cfg!(target_os = "macos") {
        "macOS asks for your admin password, then the stick is unmounted and written through /dev/rdisk."
    } else if cfg!(windows) {
        "Windows asks for administrator approval, then the drive's volumes are taken offline and the drive is written directly."
    } else {
        "Linux asks for your password through polkit, the same service the Disks panel uses. Nothing else is installed."
    }
}

pub fn drives() -> Vec<Drive> {
    let os = Os::this();
    let disks = facts(os, &Live).disks;
    let mut drives = classify(&disks, &|m| volume(os, m), &Protected::here(), os);
    for d in &mut drives {
        d.users = users_of(d);
    }
    drives
}

fn volume(os: Os, mount: &str) -> Volume {
    let label = if os == Os::Linux { linux_label(mount) } else { String::new() };
    Volume { mount: mount.into(), label, free: free_space(Path::new(mount)) }
}

fn linux_label(mount: &str) -> String {
    let Some(out) = Live.run("lsblk", &["-nr", "-o", "MOUNTPOINT,LABEL"]) else {
        return String::new();
    };
    out.lines()
        .find_map(|l| {
            let (m, label) = l.split_once(' ')?;
            (m.replace("\\x20", " ") == mount).then(|| label.replace("\\x20", " "))
        })
        .unwrap_or_default()
}

#[cfg(target_os = "linux")]
fn users_of(drive: &Drive) -> Vec<String> {
    let mounts: Vec<&str> = drive.volumes.iter().map(|v| v.mount.as_str()).collect();
    let mut found = Vec::new();
    if mounts.is_empty() {
        return found;
    }
    let Ok(procs) = std::fs::read_dir("/proc") else { return found };
    for p in procs.flatten() {
        let name = p.file_name().to_string_lossy().into_owned();
        let Ok(pid) = name.parse::<u32>() else { continue };
        let mut links = vec![p.path().join("cwd")];
        if let Ok(fds) = std::fs::read_dir(p.path().join("fd")) {
            links.extend(fds.flatten().map(|f| f.path()));
        }
        let holds = links
            .iter()
            .filter_map(|l| std::fs::read_link(l).ok())
            .any(|t| mounts.iter().any(|m| t.starts_with(m)));
        if holds {
            let comm = std::fs::read_to_string(p.path().join("comm")).unwrap_or_default();
            found.push(format!("{} (pid {pid})", comm.trim()));
        }
    }
    found.sort();
    found
}

#[cfg(target_os = "macos")]
fn users_of(drive: &Drive) -> Vec<String> {
    let mut found = Vec::new();
    for v in &drive.volumes {
        if let Some(out) = Live.run("lsof", &["-F", "pc", "+D", &v.mount]) {
            let mut pid = String::new();
            for l in out.lines() {
                if let Some(p) = l.strip_prefix('p') {
                    pid = p.to_string();
                } else if let Some(c) = l.strip_prefix('c') {
                    found.push(format!("{c} (pid {pid})"));
                }
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn users_of(_drive: &Drive) -> Vec<String> {
    Vec::new()
}

pub fn write_image(
    image: &Path,
    mut device: File,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(Phase, u64, u64),
) -> Result<Verified, WriteError> {
    let expect = fetch::unpacked_size(image);
    let file = File::open(image).map_err(|e| WriteError::Source(e.to_string()))?;
    let mut decoder =
        zstd::stream::read::Decoder::new(file).map_err(|e| WriteError::Source(e.to_string()))?;
    decoder.window_log_max(31).map_err(|e| WriteError::Source(e.to_string()))?;
    writer::write_and_verify(decoder, &mut device, expect, cancelled, progress)
}

#[cfg(target_os = "linux")]
pub fn open_for_write(device: &str) -> Result<File, String> {
    use std::os::unix::fs::OpenOptionsExt;
    let disk = device.trim_start_matches("/dev/");
    let udisks = bench_disks::udisks::Udisks2::connect().ok();
    for part in mounted_partitions(disk) {
        let udisks = udisks
            .as_ref()
            .ok_or_else(|| format!("{part} is mounted and the disk service did not answer"))?;
        udisks.unmount_device(&part).map_err(|e| format!("{part} could not be unmounted: {e}"))?;
    }
    let direct =
        std::fs::OpenOptions::new().read(true).write(true).custom_flags(libc::O_EXCL).open(device);
    match direct {
        Ok(f) => Ok(f),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            let udisks = udisks.ok_or_else(|| {
                format!("{device} needs permission and the system's disk service did not answer")
            })?;
            udisks.open_for_write(device).map_err(|e| {
                format!("{device} could not be opened for writing: {e}. Approve the polkit prompt when it appears")
            })
        }
        Err(e) => Err(format!("{device} could not be opened: {e}")),
    }
}

#[cfg(target_os = "linux")]
fn mounted_partitions(disk: &str) -> Vec<String> {
    let text = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
    let mut out: Vec<String> = text
        .lines()
        .filter_map(|l| {
            let dev = l.split_whitespace().next()?.strip_prefix("/dev/")?;
            let rest = dev.strip_prefix(disk)?;
            let own =
                rest.is_empty() || rest.trim_start_matches('p').chars().all(|c| c.is_ascii_digit());
            own.then(|| format!("/dev/{dev}"))
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

#[cfg(target_os = "macos")]
pub fn open_for_write(device: &str) -> Result<File, String> {
    let id = device.trim_start_matches("/dev/").trim_start_matches('r');
    let out = std::process::Command::new("diskutil")
        .args(["unmountDisk", &format!("/dev/{id}")])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(device)
        .map_err(|e| format!("{device} could not be opened for writing: {e}"))
}

#[cfg(windows)]
pub fn open_for_write(device: &str) -> Result<File, String> {
    let n: String = device.chars().filter(|c| c.is_ascii_digit()).collect();
    let script = format!(
        "$ErrorActionPreference='Stop'; Get-Disk -Number {n} | Where-Object PartitionStyle -ne 'RAW' | Clear-Disk -RemoveData -RemoveOEM -Confirm:$false"
    );
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "the volumes of disk {n} could not be taken offline: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(device)
        .map_err(|e| format!("{device} could not be opened for writing: {e}"))
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub fn open_for_write(device: &str) -> Result<File, String> {
    Err(format!("{device}: writing drives is not supported on this system"))
}

pub fn run_helper(args: &[String]) -> i32 {
    let (Some(image), Some(id), Some(report)) = (args.first(), args.get(1), args.get(2)) else {
        eprintln!("usage: bench-suite {HELPER_FLAG} IMAGE DRIVE REPORT");
        return 2;
    };
    let device = device_path(Os::this(), id);
    let sink = std::sync::Mutex::new(
        std::fs::OpenOptions::new().create(true).append(true).open(report).ok(),
    );
    let say = |line: String| {
        use std::io::Write;
        if let Some(f) = sink.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            let _ = writeln!(f, "{line}");
        }
    };
    let mut last = 0u64;
    let result = open_for_write(&device).and_then(|dev| {
        write_image(Path::new(image), dev, &|| false, &mut |phase, done, total| {
            if done.abs_diff(last) >= 8 << 20 || done == total {
                last = done;
                say(format!("progress {} {done} {total}", phase_word(phase)));
            }
        })
        .map_err(|e| e.to_string())
    });
    match result {
        Ok(v) => {
            say(format!("verified {} {}", v.bytes, v.sha256));
            0
        }
        Err(e) => {
            say(format!("failed {e}"));
            1
        }
    }
}

fn phase_word(p: Phase) -> &'static str {
    match p {
        Phase::Writing => "writing",
        Phase::Verifying => "verifying",
    }
}

#[cfg(any(target_os = "macos", windows, test))]
#[derive(Debug, PartialEq)]
pub enum Line {
    Progress(Phase, u64, u64),
    Verified(Verified),
    Failed(String),
}

#[cfg(any(target_os = "macos", windows, test))]
pub fn parse_line(line: &str) -> Option<Line> {
    let (kind, rest) = line.split_once(' ').unwrap_or((line, ""));
    let mut p = rest.split_whitespace();
    match kind {
        "progress" => {
            let phase = match p.next()? {
                "writing" => Phase::Writing,
                "verifying" => Phase::Verifying,
                _ => return None,
            };
            Some(Line::Progress(phase, p.next()?.parse().ok()?, p.next()?.parse().ok()?))
        }
        "verified" => Some(Line::Verified(Verified {
            bytes: p.next()?.parse().ok()?,
            sha256: p.next()?.to_string(),
        })),
        "failed" => Some(Line::Failed(rest.to_string())),
        _ => None,
    }
}

#[cfg(any(target_os = "macos", windows, test))]
pub fn follow(
    report: &Path,
    mut alive: impl FnMut() -> Option<bool>,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(Phase, u64, u64),
) -> Result<Verified, String> {
    let mut seen = 0usize;
    loop {
        if cancelled() {
            return Err(WriteError::Cancelled.to_string());
        }
        let text = std::fs::read_to_string(report).unwrap_or_default();
        for l in text.lines().skip(seen) {
            seen += 1;
            match parse_line(l) {
                Some(Line::Progress(p, d, t)) => progress(p, d, t),
                Some(Line::Verified(v)) => return Ok(v),
                Some(Line::Failed(e)) => return Err(e),
                None => {}
            }
        }
        match alive() {
            Some(clean) => {
                return Err(if clean {
                    "the writer ended without a read back. The stick is not ready".into()
                } else {
                    "the admin prompt was declined or the writer stopped. The stick is not ready"
                        .into()
                });
            }
            None => std::thread::sleep(std::time::Duration::from_millis(200)),
        }
    }
}

#[cfg(any(target_os = "macos", windows))]
pub fn run_elevated(
    image: &Path,
    drive: &Drive,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(Phase, u64, u64),
) -> Result<Verified, String> {
    let report =
        std::env::temp_dir().join(format!("bench-suite-stick-{}.report", std::process::id()));
    std::fs::write(&report, "").map_err(|e| e.to_string())?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut child = elevated_command(&exe, image, &drive.id, &report)
        .spawn()
        .map_err(|e| format!("the admin prompt could not start: {e}"))?;
    let result = follow(
        &report,
        || child.try_wait().ok().flatten().map(|s| s.success()),
        cancelled,
        progress,
    );
    if result.is_err() {
        let _ = child.kill();
    }
    let _ = std::fs::remove_file(&report);
    result
}

#[cfg(target_os = "macos")]
fn elevated_command(exe: &Path, image: &Path, id: &str, report: &Path) -> std::process::Command {
    let quote = |p: &str| format!("'{}'", p.replace('\'', "'\\''"));
    let shell = format!(
        "{} {HELPER_FLAG} {} {} {}",
        quote(&exe.display().to_string()),
        quote(&image.display().to_string()),
        quote(id),
        quote(&report.display().to_string())
    );
    let script = format!(
        "do shell script \"{}\" with administrator privileges with prompt \"Bench suite writes the USB stick\"",
        shell.replace('\\', "\\\\").replace('"', "\\\"")
    );
    let mut cmd = std::process::Command::new("osascript");
    cmd.args(["-e", &script]);
    cmd
}

#[cfg(windows)]
fn elevated_command(exe: &Path, image: &Path, id: &str, report: &Path) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    let q = |s: &str| format!("'{}'", s.replace('\'', "''"));
    let script = format!(
        "$p = Start-Process -FilePath {} -ArgumentList @('{HELPER_FLAG}', {}, {}, {}) -Verb RunAs -WindowStyle Hidden -PassThru; $p.WaitForExit(); exit $p.ExitCode",
        q(&exe.display().to_string()),
        q(&image.display().to_string()),
        q(id),
        q(&report.display().to_string())
    );
    let mut cmd = std::process::Command::new("powershell");
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
    cmd.creation_flags(0x0800_0000);
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helper_report_lines_round_trip() {
        assert_eq!(
            parse_line("progress verifying 5 10"),
            Some(Line::Progress(Phase::Verifying, 5, 10))
        );
        assert_eq!(
            parse_line("verified 100 abc"),
            Some(Line::Verified(Verified { bytes: 100, sha256: "abc".into() }))
        );
        assert_eq!(parse_line("failed no way"), Some(Line::Failed("no way".into())));
        assert_eq!(parse_line("noise"), None);
    }

    #[test]
    fn a_helper_that_dies_without_a_verdict_is_not_success() {
        let report = std::env::temp_dir().join(format!("bench-follow-{}", std::process::id()));
        std::fs::write(&report, "progress writing 1 10\n").unwrap();
        let mut seen = Vec::new();
        let err = follow(&report, || Some(false), &|| false, &mut |p, d, t| seen.push((p, d, t)))
            .unwrap_err();
        assert!(err.contains("not ready"), "{err}");
        assert_eq!(seen, [(Phase::Writing, 1, 10)]);
        std::fs::write(&report, "progress writing 1 10\nverified 10 ff\n").unwrap();
        let ok = follow(&report, || None, &|| false, &mut |_, _, _| {}).unwrap();
        assert_eq!(ok.bytes, 10);
        std::fs::remove_file(report).unwrap();
    }

    #[test]
    #[ignore = "writes the zstd image named in BENCH_STICK_IMAGE to the loop device in BENCH_STICK_LOOP"]
    fn a_real_loop_device_is_written_and_verified() {
        let image = std::env::var("BENCH_STICK_IMAGE").unwrap();
        let device = std::env::var("BENCH_STICK_LOOP").unwrap();
        assert!(
            ["/dev/loop", "/dev/rdisk", "\\\\.\\PhysicalDrive"]
                .iter()
                .any(|p| device.starts_with(p))
        );
        let dev = open_for_write(&device).unwrap();
        let v = write_image(Path::new(&image), dev, &|| false, &mut |_, _, _| {}).unwrap();
        println!("verified {} {}", v.bytes, v.sha256);
    }

    #[test]
    fn the_image_streams_from_zstd_to_a_device_file_and_reads_back() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("bench-os-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let raw: Vec<u8> = (0..3_000_000u32).map(|i| (i % 253) as u8).collect();
        let mut enc = zstd::Encoder::new(Vec::new(), 3).unwrap();
        enc.set_pledged_src_size(Some(raw.len() as u64)).unwrap();
        enc.write_all(&raw).unwrap();
        std::fs::write(dir.join("i.img.zst"), enc.finish().unwrap()).unwrap();
        let dev = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(dir.join("dev"))
            .unwrap();
        dev.set_len(4 << 20).unwrap();
        let v = write_image(&dir.join("i.img.zst"), dev, &|| false, &mut |_, _, _| {}).unwrap();
        assert_eq!(v.bytes, raw.len() as u64);
        assert_eq!(&std::fs::read(dir.join("dev")).unwrap()[..raw.len()], &raw[..]);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
