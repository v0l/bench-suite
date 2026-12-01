use super::{Cpu, Disk, Facts, Iface, Ram, Source};
use serde::Deserialize;

const QUERY: &str = include_str!("windows.ps1");

#[derive(Deserialize, Default)]
#[serde(default)]
struct Report {
    cpu: Option<WinCpu>,
    os: Option<WinOs>,
    #[serde(deserialize_with = "many")]
    net: Vec<WinNet>,
    #[serde(deserialize_with = "many")]
    ip: Vec<WinIp>,
    #[serde(deserialize_with = "many")]
    disks: Vec<WinDisk>,
    #[serde(deserialize_with = "many")]
    partitions: Vec<WinPart>,
    wlan: String,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct WinCpu {
    name: String,
    number_of_cores: u32,
    number_of_logical_processors: u32,
    max_clock_speed: u32,
    load_percentage: Option<f32>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct WinOs {
    total_visible_memory_size: u64,
    free_physical_memory: u64,
    total_virtual_memory_size: u64,
    free_virtual_memory: u64,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct WinNet {
    name: String,
    status: String,
    link_speed: String,
    media_type: String,
    interface_description: String,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct WinIp {
    interface_alias: String,
    #[serde(rename = "IPAddress")]
    ip_address: String,
    prefix_length: u32,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct WinDisk {
    index: u32,
    model: String,
    size: u64,
    interface_type: String,
    media_type: String,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct WinPart {
    disk_number: u32,
    drive_letter: String,
}

fn many<'de, D, T>(d: D) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany<T> {
        Many(Vec<T>),
        One(T),
    }
    Ok(match Option::<OneOrMany<T>>::deserialize(d)? {
        Some(OneOrMany::Many(v)) => v,
        Some(OneOrMany::One(t)) => vec![t],
        None => Vec::new(),
    })
}

pub fn facts(src: &dyn Source) -> Facts {
    let json = src.run("powershell", &["-NoProfile", "-NonInteractive", "-Command", QUERY]);
    let mut facts = parse(json.as_deref().unwrap_or("{}"));
    facts.cpu.features = x86_features();
    facts
}

pub fn link_speed(text: &str) -> Option<u32> {
    let mut w = text.split_whitespace();
    let n: f64 = w.next()?.parse().ok()?;
    let mbps = match w.next()? {
        "Gbps" => n * 1000.0,
        "Mbps" => n,
        "Kbps" => n / 1000.0,
        _ => return None,
    };
    (mbps >= 1.0).then_some(mbps.round() as u32)
}

pub fn wlan(text: &str) -> Option<(String, String, u8)> {
    let field = |k: &str| {
        text.lines().find_map(|l| {
            let (key, v) = l.split_once(" : ")?;
            (key.trim() == k).then(|| v.trim().to_string())
        })
    };
    let signal = field("Signal")?.trim_end_matches('%').parse().ok()?;
    Some((field("Name")?, field("SSID")?, signal))
}

pub fn parse(json: &str) -> Facts {
    let r: Report = serde_json::from_str(json).unwrap_or_default();
    let cpu = r.cpu.unwrap_or_default();
    let os = r.os.unwrap_or_default();
    let swap_total =
        os.total_virtual_memory_size.saturating_sub(os.total_visible_memory_size) << 10;
    let swap_used = os
        .total_virtual_memory_size
        .saturating_sub(os.free_virtual_memory)
        .saturating_sub(os.total_visible_memory_size.saturating_sub(os.free_physical_memory))
        << 10;
    let joined = wlan(&r.wlan);
    let net = r
        .net
        .iter()
        .map(|n| {
            let up = n.status == "Up";
            let wifi = n.media_type.contains("802.11") || n.interface_description.contains("Wi-Fi");
            let here = joined.as_ref().filter(|(name, _, _)| *name == n.name);
            Iface {
                name: n.name.clone(),
                wifi,
                up,
                state: n.status.to_lowercase(),
                addresses: r
                    .ip
                    .iter()
                    .filter(|a| a.interface_alias == n.name && !a.ip_address.starts_with("fe80"))
                    .map(|a| format!("{}/{}", a.ip_address, a.prefix_length))
                    .collect(),
                speed_mbps: link_speed(&n.link_speed).filter(|_| up),
                ssid: here.map(|(_, s, _)| s.clone()),
                signal: here.map(|(_, _, q)| *q),
            }
        })
        .collect();
    let disks = r
        .disks
        .iter()
        .map(|d| {
            let mut mounts: Vec<String> = r
                .partitions
                .iter()
                .filter(|p| p.disk_number == d.index && !p.drive_letter.is_empty())
                .map(|p| format!("{}:", p.drive_letter))
                .collect();
            mounts.sort();
            Disk {
                name: format!("disk {}", d.index),
                model: d.model.trim().to_string(),
                size: d.size,
                bus: if d.interface_type == "SCSI" {
                    "NVMe or SATA".into()
                } else {
                    d.interface_type.clone()
                },
                removable: d.media_type.contains("Removable") || d.media_type.contains("External"),
                mounts,
            }
        })
        .collect();
    Facts {
        cpu: Cpu {
            model: cpu.name.split_whitespace().collect::<Vec<_>>().join(" "),
            cores: cpu.number_of_cores,
            threads: cpu.number_of_logical_processors,
            base_mhz: (cpu.max_clock_speed > 0).then_some(cpu.max_clock_speed),
            max_mhz: None,
            features: Vec::new(),
            load: cpu.load_percentage,
            ticks: None,
        },
        ram: Ram {
            total: os.total_visible_memory_size << 10,
            available: os.free_physical_memory << 10,
            swap_total,
            swap_free: swap_total.saturating_sub(swap_used),
            zram: None,
        },
        net,
        disks,
    }
}

pub fn x86_features() -> Vec<String> {
    #[cfg(target_arch = "x86_64")]
    {
        let mut out = Vec::new();
        for (on, label) in [
            (std::arch::is_x86_feature_detected!("sse4.2"), "SSE4.2"),
            (std::arch::is_x86_feature_detected!("avx2"), "AVX2"),
            (std::arch::is_x86_feature_detected!("fma"), "FMA"),
            (std::arch::is_x86_feature_detected!("avx512f"), "AVX-512"),
            (std::arch::is_x86_feature_detected!("avx512bf16"), "AVX-512 BF16"),
            (std::arch::is_x86_feature_detected!("avx512fp16"), "AVX-512 FP16"),
        ] {
            if on {
                out.push(label.to_string());
            }
        }
        out
    }
    #[cfg(not(target_arch = "x86_64"))]
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::fixture::Fixture;

    #[test]
    fn the_windows_box_reads_its_ryzen_ram_lan_and_ssd() {
        let f = facts(&Fixture::new("win"));
        assert_eq!(f.cpu.model, "AMD Ryzen 5 3600 6-Core Processor");
        assert_eq!(f.cpu.cores_text(), "6 cores, 12 threads");
        assert_eq!(f.cpu.load, Some(3.0));
        assert_eq!(f.ram.total, 33476160 << 10);
        assert_eq!(f.ram.swap_total, (35573312 - 33476160) << 10);
        assert_eq!(f.net.len(), 1);
        let lan = &f.net[0];
        assert!(lan.up && !lan.wifi);
        assert_eq!(lan.speed_mbps, Some(1000));
        assert!(lan.addresses.contains(&"10.100.2.83/24".to_string()));
        assert!(!lan.addresses.iter().any(|a| a.starts_with("fe80")));
        assert_eq!(f.disks.len(), 1);
        assert_eq!(f.disks[0].model, "Samsung SSD 980 500GB");
        assert_eq!(f.disks[0].mounts, ["C:"]);
    }

    #[test]
    fn a_single_adapter_or_none_still_parses() {
        let f = parse(
            r#"{"net":{"Name":"Wi-Fi","Status":"Up","LinkSpeed":"866.7 Mbps","MediaType":"Native 802.11"},"ip":null,"wlan":"    Name                   : Wi-Fi\n    SSID                   : bench\n    Signal                 : 88%\n"}"#,
        );
        assert_eq!(f.net.len(), 1);
        assert!(f.net[0].wifi);
        assert_eq!(f.net[0].speed_mbps, Some(867));
        assert_eq!(f.net[0].ssid.as_deref(), Some("bench"));
        assert_eq!(f.net[0].signal, Some(88));
        assert!(parse("not json").net.is_empty());
    }
}
