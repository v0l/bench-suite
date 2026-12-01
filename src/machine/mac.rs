use super::{Cpu, Disk, Facts, Iface, Ram, Source};

const SYSCTL_KEYS: [&str; 13] = [
    "-i",
    "machdep.cpu.brand_string",
    "hw.physicalcpu",
    "hw.logicalcpu",
    "hw.memsize",
    "hw.cpufrequency_max",
    "hw.optional.arm.FEAT_BF16",
    "hw.optional.arm.FEAT_I8MM",
    "hw.optional.arm.FEAT_SME",
    "hw.optional.avx2_0",
    "hw.optional.avx512f",
    "vm.swapusage",
    "vm.loadavg",
];

pub fn facts(src: &dyn Source) -> Facts {
    let sysctl = src.run("sysctl", &SYSCTL_KEYS).unwrap_or_default();
    let vm = src.run("vm_stat", &[]).unwrap_or_default();
    let ifconfig = src.run("ifconfig", &[]).unwrap_or_default();
    let ports = src.run("networksetup", &["-listallhardwareports"]).unwrap_or_default();
    let disks = src.run("diskutil", &["info", "-all"]).unwrap_or_default();
    let mut net = interfaces(&ifconfig, &ports);
    if let Some(wifi) = net.iter_mut().find(|i| i.wifi && i.up)
        && let Some(ssid) =
            src.run("ipconfig", &["getsummary", &wifi.name]).and_then(|t| summary_ssid(&t))
    {
        wifi.ssid = Some(ssid);
    }
    Facts { cpu: cpu(&sysctl), ram: ram(&sysctl, &vm), net, disks: diskutil(&disks) }
}

fn get<'a>(sysctl: &'a str, key: &str) -> Option<&'a str> {
    sysctl.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(':').map(str::trim))
}

fn num(sysctl: &str, key: &str) -> Option<u64> {
    get(sysctl, key)?.parse().ok()
}

pub fn cpu(sysctl: &str) -> Cpu {
    let arm = get(sysctl, "hw.optional.arm.FEAT_BF16").is_some();
    let mut features = Vec::new();
    if arm {
        features.push("NEON".to_string());
        for (k, label) in [("FEAT_I8MM", "I8MM"), ("FEAT_BF16", "BF16"), ("FEAT_SME", "SME")] {
            if num(sysctl, &format!("hw.optional.arm.{k}")) == Some(1) {
                features.push(label.into());
            }
        }
    }
    for (k, label) in [("hw.optional.avx2_0", "AVX2"), ("hw.optional.avx512f", "AVX-512")] {
        if num(sysctl, k) == Some(1) {
            features.push(label.into());
        }
    }
    let threads = num(sysctl, "hw.logicalcpu").unwrap_or(0) as u32;
    let load = get(sysctl, "vm.loadavg")
        .and_then(|l| l.trim_start_matches('{').split_whitespace().next()?.parse::<f32>().ok())
        .filter(|_| threads > 0)
        .map(|l| (100.0 * l / threads as f32).min(100.0));
    Cpu {
        model: get(sysctl, "machdep.cpu.brand_string").unwrap_or("unknown").to_string(),
        cores: num(sysctl, "hw.physicalcpu").unwrap_or(0) as u32,
        threads,
        base_mhz: None,
        max_mhz: num(sysctl, "hw.cpufrequency_max").map(|hz| (hz / 1_000_000) as u32),
        features,
        load,
        ticks: None,
    }
}

fn megabytes(text: &str, key: &str) -> u64 {
    text.split_whitespace()
        .skip_while(|w| *w != key)
        .nth(2)
        .and_then(|v| v.trim_end_matches('M').parse::<f64>().ok())
        .map_or(0, |m| (m * 1024.0 * 1024.0) as u64)
}

pub fn ram(sysctl: &str, vm_stat: &str) -> Ram {
    let swap = get(sysctl, "vm.swapusage").unwrap_or("");
    let total = num(sysctl, "hw.memsize").unwrap_or(0);
    Ram {
        total,
        available: crate::machine::mac::available(vm_stat).min(total),
        swap_total: megabytes(swap, "total"),
        swap_free: megabytes(swap, "free"),
        zram: None,
    }
}

pub fn available(vm_stat: &str) -> u64 {
    let page = vm_stat
        .lines()
        .next()
        .and_then(|l| l.split("page size of").nth(1))
        .and_then(|r| r.split_whitespace().next())
        .and_then(|n| n.parse::<u64>().ok())
        .unwrap_or(16384);
    let pages = |key: &str| {
        vm_stat
            .lines()
            .find_map(|l| l.strip_prefix(key)?.trim().trim_end_matches('.').parse::<u64>().ok())
            .unwrap_or(0)
    };
    (pages("Pages free:")
        + pages("Pages inactive:")
        + pages("Pages speculative:")
        + pages("Pages purgeable:"))
        * page
}

fn wifi_devices(ports: &str) -> Vec<&str> {
    let mut wifi = Vec::new();
    let mut is_wifi = false;
    for l in ports.lines() {
        if let Some(p) = l.strip_prefix("Hardware Port: ") {
            is_wifi = p == "Wi-Fi" || p == "AirPort";
        } else if let Some(d) = l.strip_prefix("Device: ")
            && is_wifi
        {
            wifi.push(d.trim());
        }
    }
    wifi
}

fn hardware(ports: &str) -> Vec<&str> {
    ports.lines().filter_map(|l| l.strip_prefix("Device: ").map(str::trim)).collect()
}

pub fn interfaces(ifconfig: &str, ports: &str) -> Vec<Iface> {
    let wifi = wifi_devices(ports);
    let real = hardware(ports);
    let mut out: Vec<Iface> = Vec::new();
    for l in ifconfig.lines() {
        if !l.starts_with(['\t', ' ']) {
            let Some((name, _)) = l.split_once(':') else { continue };
            out.push(Iface {
                name: name.to_string(),
                wifi: wifi.contains(&name),
                up: false,
                state: "down".into(),
                addresses: Vec::new(),
                speed_mbps: None,
                ssid: None,
                signal: None,
            });
            continue;
        }
        let Some(cur) = out.last_mut() else { continue };
        let w: Vec<&str> = l.split_whitespace().collect();
        match w.as_slice() {
            ["status:", s, ..] => {
                cur.up = *s == "active";
                cur.state = if cur.up { "up".into() } else { "down".into() };
            }
            ["inet", ip, "netmask", mask, ..] => {
                let bits = u32::from_str_radix(mask.trim_start_matches("0x"), 16)
                    .map_or(0, |m| m.count_ones());
                cur.addresses.push(format!("{ip}/{bits}"));
            }
            ["inet6", ip, "prefixlen", len, rest @ ..]
                if !ip.starts_with("fe80") && !rest.contains(&"temporary") =>
            {
                cur.addresses.push(format!("{ip}/{len}"));
            }
            ["media:", rest @ ..] => {
                let speed = rest.iter().find_map(|m| {
                    let m = m.trim_start_matches('(');
                    m.strip_suffix("baseT")
                        .or(m.strip_suffix("baseTX"))
                        .and_then(|n| n.parse::<u32>().ok())
                });
                if let Some(s) = speed {
                    cur.speed_mbps = Some(s);
                }
            }
            _ => {}
        }
    }
    out.retain(|i| real.contains(&i.name.as_str()) && (i.up || i.wifi || !i.addresses.is_empty()));
    out
}

pub fn summary_ssid(text: &str) -> Option<String> {
    text.lines()
        .find_map(|l| l.trim().strip_prefix("SSID : ").map(|s| s.trim().to_string()))
        .filter(|s| !s.is_empty() && s != "<redacted>")
}

pub fn diskutil(text: &str) -> Vec<Disk> {
    let mut out: Vec<Disk> = Vec::new();
    let blocks: Vec<&str> = text.split("**********").collect();
    for b in &blocks {
        let field = |k: &str| {
            b.lines().find_map(|l| {
                l.trim().strip_prefix(k)?.trim_start().strip_prefix(':').map(str::trim)
            })
        };
        let Some(id) = field("Device Identifier") else { continue };
        if field("Whole") != Some("Yes") || field("Virtual") == Some("Yes") {
            continue;
        }
        let protocol = field("Protocol").unwrap_or("");
        if protocol == "Disk Image" {
            continue;
        }
        let size = field("Disk Size")
            .and_then(|s| s.split('(').nth(1))
            .and_then(|s| s.split_whitespace().next())
            .and_then(|n| n.parse().ok())
            .unwrap_or(0);
        out.push(Disk {
            name: id.to_string(),
            model: field("Device / Media Name").unwrap_or("unnamed disk").to_string(),
            size,
            bus: if protocol == "Apple Fabric" { "internal".into() } else { protocol.to_string() },
            removable: field("Removable Media").is_some_and(|r| r != "Fixed"),
            mounts: Vec::new(),
        });
    }
    let stores: Vec<(String, String)> = blocks
        .iter()
        .filter_map(|b| {
            let field = |k: &str| {
                b.lines().find_map(|l| {
                    l.trim().strip_prefix(k)?.trim_start().strip_prefix(':').map(str::trim)
                })
            };
            let at = field("Mount Point")?;
            let from = field("APFS Physical Store").or(field("Part of Whole"))?;
            Some((from.to_string(), at.to_string()))
        })
        .collect();
    for d in &mut out {
        for (from, at) in &stores {
            let owner =
                from.strip_prefix(&d.name).is_some_and(|r| r.is_empty() || r.starts_with('s'));
            let public = at == "/" || at.starts_with("/Volumes/");
            if owner && public && !d.mounts.contains(at) {
                d.mounts.push(at.clone());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::fixture::Fixture;

    #[test]
    fn the_m1_pro_reads_as_ten_cores_with_neon_and_sixteen_gib() {
        let f = facts(&Fixture::new("mac"));
        assert_eq!(f.cpu.model, "Apple M1 Pro");
        assert_eq!(f.cpu.cores_text(), "10 threads");
        assert_eq!(f.cpu.features, ["NEON"]);
        assert_eq!(f.cpu.load.map(|l| l.round()), Some(28.0));
        assert_eq!(f.ram.total, 16 << 30);
        assert!(f.ram.available > 0 && f.ram.available < f.ram.total);
        assert_eq!(f.ram.swap_total, 8192 << 20);
        assert_eq!(f.ram.swap_text(), "6.4 GiB used of 8.0 GiB");
    }

    #[test]
    fn the_mac_shows_its_wifi_and_hides_tunnels_and_idle_ports() {
        let f = facts(&Fixture::new("mac"));
        let names: Vec<&str> = f.net.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["en0"]);
        let en0 = &f.net[0];
        assert!(en0.wifi && en0.up);
        assert!(en0.addresses.contains(&"10.100.2.89/24".to_string()), "{:?}", en0.addresses);
        assert!(!en0.addresses.iter().any(|a| a.starts_with("fe80")));
    }

    #[test]
    fn the_mac_lists_the_internal_ssd_and_skips_disk_images_and_apfs_containers() {
        let f = facts(&Fixture::new("mac"));
        assert_eq!(f.disks.len(), 1, "{:?}", f.disks);
        let ssd = &f.disks[0];
        assert_eq!(ssd.model, "APPLE SSD AP1024R");
        assert_eq!(ssd.size, 1000555581440);
        assert_eq!(ssd.bus, "internal");
        assert_eq!(ssd.mounts, ["/"]);
    }

    #[test]
    fn a_redacted_ssid_is_left_out() {
        assert_eq!(summary_ssid("  SSID : <redacted>\n"), None);
        assert_eq!(summary_ssid("  SSID : bench\n"), Some("bench".into()));
    }
}
