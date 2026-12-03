pub mod gpu;
mod linux;
mod mac;
mod view;
mod windows;

pub use gpu::Gpus;
pub use view::SystemAct;

use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

const REFRESH: Duration = Duration::from_secs(3);

pub trait Source {
    fn read(&self, path: &str) -> Option<String>;
    fn list(&self, dir: &str) -> Vec<String>;
    fn link(&self, path: &str) -> Option<String>;
    fn exists(&self, path: &str) -> bool;
    fn run(&self, program: &str, args: &[&str]) -> Option<String>;
    fn addresses(&self) -> Vec<(String, String)>;
}

pub struct Live;

impl Source for Live {
    fn read(&self, path: &str) -> Option<String> {
        std::fs::read_to_string(path).ok()
    }

    fn list(&self, dir: &str) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
            .unwrap_or_default();
        names.sort();
        names
    }

    fn link(&self, path: &str) -> Option<String> {
        std::fs::canonicalize(path).ok().map(|p| p.display().to_string())
    }

    fn exists(&self, path: &str) -> bool {
        std::path::Path::new(path).exists()
    }

    fn run(&self, program: &str, args: &[&str]) -> Option<String> {
        let mut cmd = std::process::Command::new(program);
        cmd.args(args).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let out = cmd.output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    }

    fn addresses(&self) -> Vec<(String, String)> {
        if_addrs::get_if_addrs()
            .map(|all| {
                all.into_iter()
                    .map(|i| {
                        let prefix = match &i.addr {
                            if_addrs::IfAddr::V4(a) => a.prefixlen,
                            if_addrs::IfAddr::V6(a) => a.prefixlen,
                        };
                        (i.name.clone(), format!("{}/{prefix}", i.ip()))
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cpu {
    pub model: String,
    pub cores: u32,
    pub threads: u32,
    pub base_mhz: Option<u32>,
    pub max_mhz: Option<u32>,
    pub features: Vec<String>,
    pub load: Option<f32>,
    pub ticks: Option<(u64, u64)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Zram {
    pub size: u64,
    pub stored: u64,
    pub used: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ram {
    pub total: u64,
    pub available: u64,
    pub swap_total: u64,
    pub swap_free: u64,
    pub zram: Option<Zram>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Iface {
    pub name: String,
    pub wifi: bool,
    pub up: bool,
    pub state: String,
    pub addresses: Vec<String>,
    pub speed_mbps: Option<u32>,
    pub ssid: Option<String>,
    pub signal: Option<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Disk {
    pub name: String,
    pub model: String,
    pub size: u64,
    pub bus: String,
    pub removable: bool,
    pub mounts: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub cpu: Cpu,
    pub ram: Ram,
    pub net: Vec<Iface>,
    pub disks: Vec<Disk>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Os {
    Linux,
    Mac,
    Windows,
}

impl Os {
    pub fn this() -> Os {
        if cfg!(target_os = "macos") {
            Os::Mac
        } else if cfg!(windows) {
            Os::Windows
        } else {
            Os::Linux
        }
    }
}

pub fn facts(os: Os, src: &dyn Source) -> Facts {
    match os {
        Os::Linux => linux::facts(src),
        Os::Mac => mac::facts(src),
        Os::Windows => windows::facts(src),
    }
}

pub fn load_between(before: Option<(u64, u64)>, now: Option<(u64, u64)>) -> Option<f32> {
    let ((t0, i0), (t1, i1)) = (before?, now?);
    let total = t1.checked_sub(t0).filter(|t| *t > 0)?;
    let idle = i1.saturating_sub(i0).min(total);
    Some(100.0 * (total - idle) as f32 / total as f32)
}

pub fn size_text(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 { format!("{bytes} B") } else { format!("{v:.1} {}", UNITS[i]) }
}

pub fn disk_size(bytes: u64) -> String {
    bench_disks::model::size_text(bytes)
}

pub fn clock(mhz: u32) -> String {
    if mhz >= 1000 { format!("{:.2} GHz", mhz as f64 / 1000.0) } else { format!("{mhz} MHz") }
}

pub fn speed(mbps: u32) -> String {
    if mbps >= 1000 && mbps.is_multiple_of(1000) {
        format!("{} Gb/s", mbps / 1000)
    } else if mbps >= 1000 {
        format!("{:.1} Gb/s", mbps as f64 / 1000.0)
    } else {
        format!("{mbps} Mb/s")
    }
}

impl Cpu {
    pub fn cores_text(&self) -> String {
        match (self.cores, self.threads) {
            (0, 0) => "unknown".into(),
            (c, t) if c == t || c == 0 => format!("{t} threads"),
            (c, t) => format!("{c} cores, {t} threads"),
        }
    }

    pub fn clock_text(&self) -> Option<String> {
        match (self.base_mhz, self.max_mhz) {
            (Some(b), Some(m)) if b != m => Some(format!("{} base, {} max", clock(b), clock(m))),
            (_, Some(m)) => Some(format!("{} max", clock(m))),
            (Some(b), None) => Some(format!("{} base", clock(b))),
            (None, None) => None,
        }
    }
}

impl Ram {
    pub fn swap_text(&self) -> String {
        if self.swap_total == 0 {
            return "none".into();
        }
        let used = self.swap_total.saturating_sub(self.swap_free);
        format!("{} used of {}", size_text(used), size_text(self.swap_total))
    }

    pub fn zram_text(&self) -> String {
        match &self.zram {
            None => "none".into(),
            Some(z) if z.stored == 0 => format!("{} set up, empty", size_text(z.size)),
            Some(z) => format!(
                "{} set up, {} stored in {}",
                size_text(z.size),
                size_text(z.stored),
                size_text(z.used)
            ),
        }
    }
}

impl Iface {
    pub fn kind(&self) -> &'static str {
        if self.wifi { "wi-fi" } else { "wired" }
    }

    pub fn link_text(&self) -> String {
        let mut parts = vec![self.state.clone()];
        if let Some(s) = self.speed_mbps {
            parts.push(speed(s));
        }
        if let Some(ssid) = &self.ssid {
            parts.push(format!("on {ssid}"));
        }
        if let Some(sig) = self.signal {
            parts.push(format!("signal {sig}%"));
        }
        parts.join(", ")
    }
}

impl Disk {
    pub fn summary(&self) -> String {
        let mut parts = vec![disk_size(self.size), self.bus.clone()];
        if self.removable {
            parts.push("removable".into());
        }
        parts.join(", ")
    }
}

pub struct Report<'a> {
    pub facts: &'a Facts,
    pub gpus: Option<&'a Gpus>,
    pub launcher_gpu: &'a str,
}

impl Report<'_> {
    pub fn text(&self) -> String {
        let f = self.facts;
        let mut out = format!("bench suite {} system report\n\n", env!("CARGO_PKG_VERSION"));
        let line = |out: &mut String, k: &str, v: &str| out.push_str(&format!("  {k:<10} {v}\n"));
        out.push_str("CPU\n");
        line(&mut out, "model", &f.cpu.model);
        line(&mut out, "cores", &f.cpu.cores_text());
        if let Some(c) = f.cpu.clock_text() {
            line(&mut out, "clock", &c);
        }
        let features =
            if f.cpu.features.is_empty() { "none".into() } else { f.cpu.features.join(" ") };
        line(&mut out, "features", &features);
        if let Some(l) = f.cpu.load {
            line(&mut out, "load", &format!("{l:.0}%"));
        }
        out.push_str("\nGPU\n");
        match self.gpus {
            None => line(&mut out, "probe", "not finished"),
            Some(g) => g.text(&mut out),
        }
        if !self.launcher_gpu.is_empty() {
            line(&mut out, "launcher", self.launcher_gpu.trim_start_matches("bench-suite: "));
        }
        out.push_str("\nRAM\n");
        line(&mut out, "total", &size_text(f.ram.total));
        line(&mut out, "available", &size_text(f.ram.available));
        line(&mut out, "swap", &f.ram.swap_text());
        line(&mut out, "zram", &f.ram.zram_text());
        out.push_str("\nNET\n");
        if f.net.is_empty() {
            line(&mut out, "none", "no network interfaces");
        }
        for i in &f.net {
            let addr =
                if i.addresses.is_empty() { "no address".into() } else { i.addresses.join(" ") };
            line(&mut out, &i.name, &format!("{}, {}, {addr}", i.kind(), i.link_text()));
        }
        out.push_str("\nDISKS\n");
        for d in &f.disks {
            let mounts =
                if d.mounts.is_empty() { "not mounted".into() } else { d.mounts.join(" ") };
            line(&mut out, &d.name, &format!("{}, {}, {mounts}", d.model, d.summary()));
        }
        out
    }
}

pub fn run_report() -> Option<i32> {
    if std::env::args().nth(1).as_deref() != Some("--system-report") {
        return None;
    }
    let facts = facts(Os::this(), &Live);
    let gpus = gpu::probe(&Live);
    print!("{}", Report { facts: &facts, gpus: Some(&gpus), launcher_gpu: "" }.text());
    Some(0)
}

type FactsDone = (Facts, Instant);

pub struct System {
    pub open: bool,
    pub live: bool,
    pub facts: Option<Facts>,
    pub gpus: Option<Gpus>,
    pub copied: Option<Instant>,
    pub stick: crate::stick::Stick,
    busy: bool,
    probing: bool,
    listed: Option<Instant>,
    facts_done: (Sender<FactsDone>, Receiver<FactsDone>),
    gpus_done: (Sender<Gpus>, Receiver<Gpus>),
}

impl Default for System {
    fn default() -> Self {
        Self {
            open: false,
            live: false,
            facts: None,
            gpus: None,
            copied: None,
            stick: crate::stick::Stick::default(),
            busy: false,
            probing: false,
            listed: None,
            facts_done: channel(),
            gpus_done: channel(),
        }
    }
}

impl System {
    pub fn new() -> Self {
        Self { live: true, stick: crate::stick::Stick::new(), ..Self::default() }
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        while let Ok((mut facts, _)) = self.facts_done.1.try_recv() {
            let before = self.facts.as_ref().and_then(|f| f.cpu.ticks);
            if facts.cpu.load.is_none() {
                facts.cpu.load = load_between(before, facts.cpu.ticks);
            }
            self.facts = Some(facts);
            self.busy = false;
        }
        while let Ok(gpus) = self.gpus_done.1.try_recv() {
            self.gpus = Some(gpus);
            self.probing = false;
        }
        self.stick.poll(ctx, self.open && self.live);
        if !self.open || !self.live {
            return;
        }
        if self.gpus.is_none() && !self.probing {
            self.probing = true;
            let tx = self.gpus_done.0.clone();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(gpu::probe(&Live));
                ctx.request_repaint();
            });
        }
        if !self.busy && self.listed.is_none_or(|t| t.elapsed() >= REFRESH) {
            self.busy = true;
            self.listed = Some(Instant::now());
            let tx = self.facts_done.0.clone();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send((facts(Os::this(), &Live), Instant::now()));
                ctx.request_repaint();
            });
        }
        ctx.request_repaint_after(REFRESH);
    }
}

#[cfg(test)]
pub mod fixture {
    use super::Source;
    use std::path::PathBuf;

    pub struct Fixture {
        root: PathBuf,
    }

    impl Fixture {
        pub fn new(name: &str) -> Fixture {
            Fixture {
                root: PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/fixtures/machine")
                    .join(name),
            }
        }

        fn path(&self, p: &str) -> PathBuf {
            self.root.join(p.trim_start_matches('/'))
        }
    }

    impl Source for Fixture {
        fn read(&self, path: &str) -> Option<String> {
            std::fs::read_to_string(self.path(path)).ok()
        }

        fn list(&self, dir: &str) -> Vec<String> {
            let mut names: Vec<String> = std::fs::read_dir(self.path(dir))
                .map(|d| {
                    d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()
                })
                .unwrap_or_default();
            names.sort();
            names
        }

        fn link(&self, path: &str) -> Option<String> {
            let links = std::fs::read_to_string(self.root.join("links")).ok()?;
            links.lines().find_map(|l| {
                let (from, to) = l.split_once(' ')?;
                (from == path).then(|| to.to_string())
            })
        }

        fn exists(&self, path: &str) -> bool {
            self.path(path).exists()
        }

        fn run(&self, program: &str, _args: &[&str]) -> Option<String> {
            std::fs::read_to_string(self.root.join(program)).ok()
        }

        fn addresses(&self) -> Vec<(String, String)> {
            let text = std::fs::read_to_string(self.root.join("ip-addr")).unwrap_or_default();
            text.lines()
                .filter_map(|l| {
                    let mut w = l.split_whitespace();
                    let name = w.nth(1)?.trim_end_matches(':').to_string();
                    let addr = w.nth(1)?.to_string();
                    Some((name, addr))
                })
                .collect()
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn desktop_facts() -> Facts {
        let mut f = facts(Os::Linux, &fixture::Fixture::new("desktop"));
        f.cpu.load = Some(37.0);
        f
    }

    #[test]
    fn load_is_the_busy_share_of_ticks_between_two_reads() {
        assert_eq!(load_between(Some((1000, 900)), Some((2000, 1650))), Some(25.0));
        assert_eq!(load_between(None, Some((2000, 1650))), None);
        assert_eq!(load_between(Some((2000, 1650)), Some((2000, 1650))), None);
    }

    #[test]
    fn sizes_and_speeds_read_like_a_person_would_say_them() {
        assert_eq!(size_text(65177344 << 10), "62.2 GiB");
        assert_eq!(speed(10000), "10 Gb/s");
        assert_eq!(speed(2500), "2.5 Gb/s");
        assert_eq!(speed(100), "100 Mb/s");
        assert_eq!(clock(5487), "5.49 GHz");
    }
}
