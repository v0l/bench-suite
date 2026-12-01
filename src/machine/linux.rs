use super::{Cpu, Disk, Facts, Iface, Ram, Source, Zram};
use std::collections::BTreeSet;

const X86_FEATURES: [(&str, &str); 7] = [
    ("sse4_2", "SSE4.2"),
    ("avx2", "AVX2"),
    ("fma", "FMA"),
    ("avx512f", "AVX-512"),
    ("avx512_bf16", "AVX-512 BF16"),
    ("avx512_fp16", "AVX-512 FP16"),
    ("amx_tile", "AMX"),
];
const ARM_FEATURES: [(&str, &str); 5] = [
    ("asimd", "NEON"),
    ("asimddp", "dot product"),
    ("i8mm", "I8MM"),
    ("bf16", "BF16"),
    ("sve", "SVE"),
];
const SKIPPED_DISKS: [&str; 5] = ["loop", "ram", "zram", "dm-", "md"];

pub fn facts(src: &dyn Source) -> Facts {
    let mounts = src.read("/proc/mounts").unwrap_or_default();
    Facts { cpu: cpu(src), ram: ram(src), net: net(src), disks: disks(src, &mounts) }
}

fn field<'a>(block: &'a str, key: &str) -> Option<&'a str> {
    block.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        (k.trim() == key).then(|| v.trim())
    })
}

fn khz(src: &dyn Source, file: &str) -> Option<u32> {
    let text = src.read(&format!("/sys/devices/system/cpu/cpu0/cpufreq/{file}"))?;
    text.trim().parse::<u32>().ok().filter(|k| *k > 0).map(|k| k / 1000)
}

pub fn cpu(src: &dyn Source) -> Cpu {
    let info = src.read("/proc/cpuinfo").unwrap_or_default();
    let blocks: Vec<&str> = info.split("\n\n").filter(|b| b.contains("processor")).collect();
    let first = blocks.first().copied().unwrap_or("");
    let model = field(first, "model name")
        .or_else(|| field(&info, "Hardware"))
        .or_else(|| field(&info, "Model"))
        .unwrap_or("unknown")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let threads = blocks.len() as u32;
    let sockets: BTreeSet<&str> = blocks.iter().filter_map(|b| field(b, "physical id")).collect();
    let per_socket = field(first, "cpu cores").and_then(|c| c.parse::<u32>().ok());
    let cores = per_socket.map_or(threads, |c| c * sockets.len().max(1) as u32);
    let flags: BTreeSet<&str> = field(first, "flags")
        .or_else(|| field(first, "Features"))
        .unwrap_or("")
        .split_whitespace()
        .collect();
    let table: &[(&str, &str)] =
        if field(first, "flags").is_some() { &X86_FEATURES } else { &ARM_FEATURES };
    let features =
        table.iter().filter(|(f, _)| flags.contains(f)).map(|(_, l)| l.to_string()).collect();
    let listed_mhz = field(first, "cpu MHz").and_then(|m| m.parse::<f64>().ok()).map(|m| m as u32);
    let base_mhz = khz(src, "base_frequency");
    let max_mhz = khz(src, "cpuinfo_max_freq").or(listed_mhz.filter(|_| base_mhz.is_none()));
    Cpu {
        model,
        cores,
        threads,
        base_mhz,
        max_mhz,
        features,
        load: None,
        ticks: src.read("/proc/stat").as_deref().and_then(ticks),
    }
}

pub fn ticks(stat: &str) -> Option<(u64, u64)> {
    let line = stat.lines().find(|l| l.starts_with("cpu "))?;
    let n: Vec<u64> = line.split_whitespace().skip(1).filter_map(|v| v.parse().ok()).collect();
    if n.len() < 4 {
        return None;
    }
    let total = n.iter().take(8).sum();
    let idle = n[3] + n.get(4).copied().unwrap_or(0);
    Some((total, idle))
}

pub fn meminfo(text: &str, key: &str) -> u64 {
    text.lines()
        .find_map(|l| {
            let (k, v) = l.split_once(':')?;
            (k == key).then(|| v.split_whitespace().next()?.parse::<u64>().ok())?
        })
        .map_or(0, |kb| kb << 10)
}

pub fn ram(src: &dyn Source) -> Ram {
    let m = src.read("/proc/meminfo").unwrap_or_default();
    let zram = src.list("/sys/block").into_iter().filter(|d| d.starts_with("zram")).fold(
        None,
        |acc: Option<Zram>, d| {
            let size = src
                .read(&format!("/sys/block/{d}/disksize"))
                .and_then(|s| s.trim().parse::<u64>().ok())
                .unwrap_or(0);
            if size == 0 {
                return acc;
            }
            let stat: Vec<u64> = src
                .read(&format!("/sys/block/{d}/mm_stat"))
                .unwrap_or_default()
                .split_whitespace()
                .filter_map(|v| v.parse().ok())
                .collect();
            let mut z = acc.unwrap_or_default();
            z.size += size;
            z.stored += stat.first().copied().unwrap_or(0);
            z.used += stat.get(2).copied().unwrap_or(0);
            Some(z)
        },
    );
    Ram {
        total: meminfo(&m, "MemTotal"),
        available: meminfo(&m, "MemAvailable"),
        swap_total: meminfo(&m, "SwapTotal"),
        swap_free: meminfo(&m, "SwapFree"),
        zram,
    }
}

pub fn nmcli_wifi(text: &str) -> Vec<(String, String, u8)> {
    text.lines()
        .filter_map(|l| {
            let parts = split_escaped(l);
            if parts.len() < 4 || parts[0] != "yes" {
                return None;
            }
            Some((parts[3].clone(), parts[1].clone(), parts[2].parse().ok()?))
        })
        .collect()
}

fn split_escaped(line: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(n) = chars.next() {
                    out.last_mut().unwrap().push(n);
                }
            }
            ':' => out.push(String::new()),
            c => out.last_mut().unwrap().push(c),
        }
    }
    out
}

pub fn wireless_quality(text: &str, iface: &str) -> Option<u8> {
    text.lines().skip(2).find_map(|l| {
        let (name, rest) = l.split_once(':')?;
        if name.trim() != iface {
            return None;
        }
        let q: f32 = rest.split_whitespace().nth(1)?.trim_end_matches('.').parse().ok()?;
        Some(((q / 70.0) * 100.0).round().clamp(0.0, 100.0) as u8)
    })
}

pub fn net(src: &dyn Source) -> Vec<Iface> {
    let addresses = src.addresses();
    let wifi = src.run(
        "nmcli",
        &["-t", "-f", "ACTIVE,SSID,SIGNAL,DEVICE", "device", "wifi", "list", "--rescan", "no"],
    );
    let wifi = nmcli_wifi(&wifi.unwrap_or_default());
    let wireless = src.read("/proc/net/wireless").unwrap_or_default();
    src.list("/sys/class/net")
        .into_iter()
        .filter(|n| src.link(&format!("/sys/class/net/{n}/device")).is_some())
        .map(|name| {
            let base = format!("/sys/class/net/{name}");
            let state =
                src.read(&format!("{base}/operstate")).unwrap_or_default().trim().to_string();
            let up = state == "up";
            let is_wifi = src.exists(&format!("{base}/wireless"));
            let speed_mbps = src
                .read(&format!("{base}/speed"))
                .and_then(|s| s.trim().parse::<i64>().ok())
                .filter(|s| *s > 0 && up)
                .map(|s| s as u32);
            let joined = wifi.iter().find(|(dev, _, _)| *dev == name);
            Iface {
                addresses: addresses
                    .iter()
                    .filter(|(n, a)| *n == name && !a.starts_with("fe80"))
                    .map(|(_, a)| a.clone())
                    .collect(),
                wifi: is_wifi,
                up,
                state: if state.is_empty() || state == "unknown" {
                    "unknown".into()
                } else {
                    state
                },
                speed_mbps,
                ssid: joined.map(|(_, s, _)| s.clone()),
                signal: joined.map(|(_, _, q)| *q).or_else(|| wireless_quality(&wireless, &name)),
                name,
            }
        })
        .collect()
}

pub fn bus_of(path: &str, name: &str) -> &'static str {
    if path.contains("/usb") {
        "USB"
    } else if name.starts_with("nvme") || path.contains("/nvme") {
        "NVMe"
    } else if path.contains("virtio") || name.starts_with("vd") {
        "virtio"
    } else if name.starts_with("mmcblk") {
        "SD or eMMC"
    } else if path.contains("/ata") {
        "SATA"
    } else if name.starts_with("sr") {
        "optical"
    } else {
        "other"
    }
}

pub fn mounts_of(mounts: &str, disk: &str) -> Vec<String> {
    let mut found: Vec<String> = mounts
        .lines()
        .filter_map(|l| {
            let mut w = l.split_whitespace();
            let dev = w.next()?.strip_prefix("/dev/")?;
            let at = w.next()?;
            let part = dev.strip_prefix(disk)?;
            let own =
                part.is_empty() || part.trim_start_matches('p').chars().all(|c| c.is_ascii_digit());
            own.then(|| at.replace("\\040", " "))
        })
        .collect();
    found.dedup();
    found
}

pub fn disk_model(vendor: &str, model: &str, bus: &str) -> String {
    let vendor = vendor.trim();
    let vendor = if vendor == "ATA" || vendor.starts_with("0x") || model.starts_with(vendor) {
        ""
    } else {
        vendor
    };
    let name =
        [vendor, model.trim()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
    match name.is_empty() {
        false => name,
        true if bus == "virtio" => "virtio disk".into(),
        true => "unnamed disk".into(),
    }
}

pub fn disks(src: &dyn Source, mounts: &str) -> Vec<Disk> {
    src.list("/sys/block")
        .into_iter()
        .filter(|d| !SKIPPED_DISKS.iter().any(|s| d.starts_with(s)))
        .filter_map(|name| {
            let base = format!("/sys/block/{name}");
            let sectors: u64 = src.read(&format!("{base}/size"))?.trim().parse().ok()?;
            if sectors == 0 {
                return None;
            }
            let path = src.link(&format!("{base}/device")).unwrap_or_default();
            let read = |f: &str| {
                src.read(&format!("{base}/device/{f}")).unwrap_or_default().trim().to_string()
            };
            let bus = bus_of(&path, &name);
            Some(Disk {
                bus: bus.into(),
                model: disk_model(&read("vendor"), &read("model"), bus),
                size: sectors * 512,
                removable: src.read(&format!("{base}/removable")).is_some_and(|r| r.trim() == "1"),
                mounts: mounts_of(mounts, &name),
                name,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::fixture::Fixture;

    #[test]
    fn the_desktop_cpu_is_a_24_core_threadripper_with_avx512() {
        let c = cpu(&Fixture::new("desktop"));
        assert_eq!(c.model, "AMD Ryzen Threadripper 9960X 24-Cores");
        assert_eq!((c.cores, c.threads), (24, 48));
        assert_eq!(c.max_mhz, Some(5487));
        assert_eq!(c.cores_text(), "24 cores, 48 threads");
        assert_eq!(c.features, ["SSE4.2", "AVX2", "FMA", "AVX-512", "AVX-512 BF16"]);
        assert!(c.ticks.is_some_and(|(t, i)| t > i && i > 0));
    }

    #[test]
    fn the_desktop_ram_has_a_swap_file_and_no_zram() {
        let r = ram(&Fixture::new("desktop"));
        assert_eq!(r.total, 65177344 << 10);
        assert!(r.available > 0 && r.available < r.total);
        assert_eq!(r.swap_total, 50331644 << 10);
        assert_eq!(r.zram, None);
        assert_eq!(r.zram_text(), "none");
    }

    #[test]
    fn the_desktop_lists_its_physical_interfaces_only() {
        let n = net(&Fixture::new("desktop"));
        let names: Vec<&str> = n.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["enp129s0np0", "enp97s0", "enp98s0", "wlp99s0"]);
        let lan = &n[1];
        assert!(lan.up && !lan.wifi);
        assert_eq!(lan.speed_mbps, Some(10000));
        assert!(lan.addresses.contains(&"10.100.2.34/24".to_string()), "{:?}", lan.addresses);
        assert!(!lan.addresses.iter().any(|a| a.starts_with("fe80")));
        let wifi = &n[3];
        assert!(wifi.wifi && !wifi.up);
        assert_eq!(wifi.speed_mbps, None);
        assert_eq!(wifi.link_text(), "down");
    }

    #[test]
    fn the_desktop_disks_carry_bus_model_and_mounts_and_skip_empty_card_slots() {
        let d =
            disks(&Fixture::new("desktop"), &Fixture::new("desktop").read("/proc/mounts").unwrap());
        let nvme = d.iter().find(|d| d.name == "nvme0n1").unwrap();
        assert_eq!(nvme.bus, "NVMe");
        assert_eq!(nvme.model, "Samsung SSD 9100 PRO 4TB");
        assert_eq!(nvme.mounts, ["/", "/boot/efi"]);
        let data = d.iter().find(|d| d.name == "nvme1n1").unwrap();
        assert_eq!(data.mounts, ["/mnt/data", "/tmp"]);
        let usb = d.iter().find(|d| d.name == "sde").unwrap();
        assert_eq!(usb.bus, "USB");
        assert_eq!(usb.size, 19532873728 * 512);
        assert!(!d.iter().any(|d| ["sda", "sdb", "sdc", "sdd"].contains(&d.name.as_str())));
    }

    #[test]
    fn a_virtio_disk_is_not_named_by_its_pci_vendor_id() {
        assert_eq!(disk_model("0x1af4", "", "virtio"), "virtio disk");
        assert_eq!(disk_model("ATA", "Samsung SSD 870", "SATA"), "Samsung SSD 870");
        assert_eq!(disk_model("", "", "NVMe"), "unnamed disk");
    }

    #[test]
    fn nmcli_names_the_joined_network_with_escaped_colons() {
        let t = "no:Neighbour:40:wlan0\nyes:Bench\\:Lab:72:wlan0\n";
        assert_eq!(nmcli_wifi(t), [("wlan0".to_string(), "Bench:Lab".to_string(), 72)]);
    }

    #[test]
    fn proc_net_wireless_quality_becomes_a_percentage() {
        let t = "Inter-| sta-|   Quality\n face | tus | link level noise\n wlan0: 0000   49.  -61.  -256 0 0 0 0 0 0\n";
        assert_eq!(wireless_quality(t, "wlan0"), Some(70));
        assert_eq!(wireless_quality(t, "wlan1"), None);
    }

    #[test]
    fn mounts_belong_to_the_disk_not_to_a_longer_name() {
        let m = "/dev/sda1 /a ext4 rw 0 0\n/dev/sdab1 /b ext4 rw 0 0\n/dev/mmcblk0p2 /media/My\\040Card vfat rw 0 0\n";
        assert_eq!(mounts_of(m, "sda"), ["/a"]);
        assert_eq!(mounts_of(m, "mmcblk0"), ["/media/My Card"]);
    }
}
