use std::io::{self, Read, Seek, SeekFrom};

const EXT_MAGIC: u16 = 0xEF53;
const EXT_INCOMPAT_RECOVER: u32 = 0x0004;
const EXT_INCOMPAT_JOURNAL_DEV: u32 = 0x0008;
const EXFAT_VOLUME_DIRTY: u16 = 0x0002;
const NTFS_VOLUME_DIRTY: u16 = 0x0001;
const NTFS_VOLUME_INFORMATION: u32 = 0x70;

fn read_at<R: Read + Seek>(dev: &mut R, at: u64, len: usize) -> io::Result<Vec<u8>> {
    dev.seek(SeekFrom::Start(at))?;
    let mut buf = vec![0; len];
    dev.read_exact(&mut buf)?;
    Ok(buf)
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().expect("4 bytes"))
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().expect("8 bytes"))
}

pub fn dirty<R: Read + Seek>(fstype: &str, dev: &mut R) -> io::Result<bool> {
    match fstype {
        "ext3" | "ext4" => ext_dirty(dev),
        "exfat" => exfat_dirty(dev),
        "ntfs" => ntfs_dirty(dev),
        _ => Ok(false),
    }
}

pub fn ext_dirty<R: Read + Seek>(dev: &mut R) -> io::Result<bool> {
    let sb = read_at(dev, 1024, 1024)?;
    if u16_at(&sb, 0x38) != EXT_MAGIC {
        return Err(io::Error::other("not an ext superblock"));
    }
    let incompat = u32_at(&sb, 0x60);
    Ok(incompat & EXT_INCOMPAT_RECOVER != 0 && incompat & EXT_INCOMPAT_JOURNAL_DEV == 0)
}

pub fn exfat_dirty<R: Read + Seek>(dev: &mut R) -> io::Result<bool> {
    let boot = read_at(dev, 0, 512)?;
    if &boot[3..11] != b"EXFAT   " {
        return Err(io::Error::other("not an exfat boot sector"));
    }
    Ok(u16_at(&boot, 106) & EXFAT_VOLUME_DIRTY != 0)
}

pub fn ntfs_dirty<R: Read + Seek>(dev: &mut R) -> io::Result<bool> {
    let boot = read_at(dev, 0, 512)?;
    if &boot[3..11] != b"NTFS    " {
        return Err(io::Error::other("not an ntfs boot sector"));
    }
    let sector = u16_at(&boot, 0x0B) as u64;
    let cluster = sector * boot[0x0D] as u64;
    let mft = u64_at(&boot, 0x30) * cluster;
    let per = boot[0x40] as i8;
    let record = if per < 0 { 1u64 << (-per as u32) } else { per as u64 * cluster };
    if sector == 0 || record == 0 || record > 65_536 {
        return Err(io::Error::other("odd ntfs geometry"));
    }
    let mut rec = read_at(dev, mft + 3 * record, record as usize)?;
    if &rec[0..4] != b"FILE" {
        return Err(io::Error::other("no $Volume record"));
    }
    fixup(&mut rec, sector as usize)?;
    let mut at = u16_at(&rec, 0x14) as usize;
    while at + 16 <= rec.len() {
        let kind = u32_at(&rec, at);
        if kind == 0xFFFF_FFFF {
            break;
        }
        let len = u32_at(&rec, at + 4) as usize;
        if len == 0 || at + len > rec.len() {
            break;
        }
        if kind == NTFS_VOLUME_INFORMATION && rec[at + 8] == 0 {
            let value = at + u16_at(&rec, at + 0x14) as usize;
            if value + 12 <= rec.len() {
                return Ok(u16_at(&rec, value + 10) & NTFS_VOLUME_DIRTY != 0);
            }
        }
        at += len;
    }
    Err(io::Error::other("no volume information in $Volume"))
}

fn fixup(rec: &mut [u8], sector: usize) -> io::Result<()> {
    let off = u16_at(rec, 4) as usize;
    let count = u16_at(rec, 6) as usize;
    if off + count * 2 > rec.len() || count == 0 {
        return Err(io::Error::other("bad update sequence"));
    }
    let usn = [rec[off], rec[off + 1]];
    for i in 1..count {
        let end = i * sector - 2;
        if end + 2 > rec.len() {
            break;
        }
        if rec[end..end + 2] != usn {
            return Err(io::Error::other("torn ntfs record"));
        }
        rec[end] = rec[off + i * 2];
        rec[end + 1] = rec[off + i * 2 + 1];
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq)]
pub struct MountInfo {
    pub source: String,
    pub target: String,
    pub read_only: bool,
}

fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\'
            && i + 3 < b.len()
            && let Ok(v) = u8::from_str_radix(&s[i + 1..i + 4], 8)
        {
            out.push(v);
            i += 4;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn mountinfo(text: &str) -> Vec<MountInfo> {
    text.lines()
        .filter_map(|line| {
            let (left, right) = line.split_once(" - ")?;
            let left: Vec<&str> = left.split(' ').collect();
            let right: Vec<&str> = right.split(' ').collect();
            let target = unescape(left.get(4)?);
            let mount_ro = left.get(5)?.split(',').any(|o| o == "ro");
            let super_ro = right.get(2).is_some_and(|o| o.split(',').any(|o| o == "ro"));
            Some(MountInfo {
                source: unescape(right.get(1)?),
                target,
                read_only: mount_ro || super_ro,
            })
        })
        .collect()
}

pub fn mounts() -> Vec<MountInfo> {
    std::fs::read_to_string("/proc/self/mountinfo").map(|t| mountinfo(&t)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::process::Command;

    fn mkfs(
        tool: &str,
        args: &[&str],
        size: u64,
    ) -> Option<(tempfile::TempDir, std::path::PathBuf)> {
        let dir = tempfile::tempdir().unwrap();
        let img = dir.path().join("fs.img");
        std::fs::File::create(&img).unwrap().set_len(size).unwrap();
        let found = ["/usr/sbin", "/sbin", "/usr/bin"]
            .iter()
            .map(|d| std::path::Path::new(d).join(tool))
            .find(|p| p.exists())?;
        let ok = Command::new(found).args(args).arg(&img).output().ok()?.status.success();
        ok.then_some((dir, img))
    }

    #[test]
    fn ext4_needs_recovery_is_read_from_the_superblock() {
        let Some((_d, img)) = mkfs("mkfs.ext4", &["-q", "-F", "-L", "T"], 16 << 20) else {
            eprintln!("skipped: no mkfs.ext4");
            return;
        };
        let mut bytes = std::fs::read(&img).unwrap();
        assert!(!ext_dirty(&mut Cursor::new(&bytes)).unwrap());
        let at = 1024 + 0x60;
        let v = u32_at(&bytes, at) | EXT_INCOMPAT_RECOVER;
        bytes[at..at + 4].copy_from_slice(&v.to_le_bytes());
        assert!(dirty("ext4", &mut Cursor::new(&bytes)).unwrap());
        assert!(ext_dirty(&mut Cursor::new(vec![0u8; 4096])).is_err());
    }

    #[test]
    fn exfat_volume_dirty_is_read_from_the_boot_sector() {
        let Some((_d, img)) = mkfs("mkfs.exfat", &["-L", "T"], 16 << 20) else {
            eprintln!("skipped: no mkfs.exfat");
            return;
        };
        let mut bytes = std::fs::read(&img).unwrap();
        assert!(!exfat_dirty(&mut Cursor::new(&bytes)).unwrap());
        bytes[106] |= EXFAT_VOLUME_DIRTY as u8;
        assert!(exfat_dirty(&mut Cursor::new(&bytes)).unwrap());
    }

    #[test]
    fn ntfs_dirty_is_read_from_volume_information() {
        let Some((_d, img)) = mkfs("mkfs.ntfs", &["-Q", "-F", "-q", "-L", "T"], 32 << 20) else {
            eprintln!("skipped: no mkfs.ntfs");
            return;
        };
        let bytes = std::fs::read(&img).unwrap();
        assert!(!ntfs_dirty(&mut Cursor::new(&bytes)).unwrap());
        let marked = mark_ntfs_dirty(bytes);
        assert!(ntfs_dirty(&mut Cursor::new(&marked)).unwrap());
    }

    fn mark_ntfs_dirty(mut bytes: Vec<u8>) -> Vec<u8> {
        let sector = u16_at(&bytes, 0x0B) as usize;
        let cluster = sector * bytes[0x0D] as usize;
        let mft = u64_at(&bytes, 0x30) as usize * cluster;
        let per = bytes[0x40] as i8;
        let record = if per < 0 { 1usize << (-per as u32) } else { per as usize * cluster };
        let base = mft + 3 * record;
        let mut rec = bytes[base..base + record].to_vec();
        fixup(&mut rec, sector).unwrap();
        let mut at = u16_at(&rec, 0x14) as usize;
        loop {
            let kind = u32_at(&rec, at);
            let len = u32_at(&rec, at + 4) as usize;
            if kind == NTFS_VOLUME_INFORMATION {
                let value = at + u16_at(&rec, at + 0x14) as usize;
                let flag_at = base + value + 10;
                let on_seam = (value + 10) % sector == sector - 2;
                assert!(!on_seam);
                bytes[flag_at] |= NTFS_VOLUME_DIRTY as u8;
                return bytes;
            }
            at += len;
        }
    }

    #[test]
    fn mountinfo_lines_give_target_source_and_read_only() {
        let text = "36 35 98:0 / /media/bench/my\\040disk rw,noatime master:1 - ext4 /dev/vdb ro,errors=continue\n\
                    37 35 98:1 / /media/bench/card rw,nosuid shared:2 - exfat /dev/vdc rw,uid=1000\n";
        let m = mountinfo(text);
        assert_eq!(m[0].target, "/media/bench/my disk");
        assert_eq!(m[0].source, "/dev/vdb");
        assert!(m[0].read_only);
        assert!(!m[1].read_only);
    }
}
