pub mod fetch;
mod os;
pub mod plan;
mod view;
pub mod writer;

pub use os::{HELPER_FLAG, run_helper};

use fetch::Image;
use plan::{Drive, Refusal};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};
use writer::{Phase, Verified};

const REFRESH: Duration = Duration::from_secs(3);
const GIB: u64 = 1 << 30;
pub const DOCS: &str = "https://github.com/v0l/bench-suite/blob/master/docs/design/usb-image.md";
pub const KEY_SHA256: &str = "62:BE:C7:B4:EE:68:AE:A7:3C:FB:C8:A1:2F:71:A4:A2:7B:2C:F8:4E:46:F9:2D:83:15:84:0E:DE:4A:2F:0A:A5";

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Idle,
    Downloading { done: u64, total: u64 },
    Choosing,
    Confirm,
    Writing { phase: Phase, done: u64, total: u64 },
    Done(Verified),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Release,
    File,
}

enum Event {
    Release(Result<Option<Image>, String>),
    Progress(u64, u64),
    Fetched(Result<(PathBuf, u64), String>),
    Drives(Vec<Drive>),
    Write(Phase, u64, u64),
    Wrote(Result<Verified, String>),
}

pub struct Stick {
    pub enabled: bool,
    pub phone: bool,
    pub step: Step,
    pub source: Source,
    pub release: Option<Result<Option<Image>, String>>,
    pub file_text: String,
    pub image: Option<PathBuf>,
    pub unpacked: Option<u64>,
    pub drives: Vec<Drive>,
    pub chosen: Option<String>,
    pub typed: String,
    pub keep: bool,
    pub refused: Option<String>,
    asking: bool,
    listing: bool,
    listed: Option<Instant>,
    stop: Arc<AtomicBool>,
    events: (Sender<Event>, Receiver<Event>),
}

impl Default for Stick {
    fn default() -> Self {
        Self {
            enabled: false,
            phone: false,
            step: Step::Idle,
            source: Source::Release,
            release: None,
            file_text: String::new(),
            image: None,
            unpacked: None,
            drives: Vec::new(),
            chosen: None,
            typed: String::new(),
            keep: false,
            refused: None,
            asking: false,
            listing: false,
            listed: None,
            stop: Arc::new(AtomicBool::new(false)),
            events: channel(),
        }
    }
}

impl Stick {
    pub fn new() -> Self {
        Self { enabled: crate::image::seed().is_none(), ..Self::default() }
    }

    pub fn available(&self) -> Option<&'static str> {
        os::cannot_write_here().or(self.phone.then_some(os::PHONE_NOTE))
    }

    pub fn latest(&self) -> Option<&Image> {
        self.release.as_ref().and_then(|r| r.as_ref().ok()).and_then(|i| i.as_ref())
    }

    pub fn need(&self) -> u64 {
        match (self.unpacked, self.latest(), &self.source) {
            (Some(n), _, _) => n,
            (None, Some(i), Source::Release) => i.bytes * 2,
            _ => GIB,
        }
    }

    pub fn chosen_drive(&self) -> Option<&Drive> {
        self.chosen.as_ref().and_then(|id| self.drives.iter().find(|d| &d.id == id))
    }

    pub fn typed_matches(&self) -> bool {
        let Some(d) = self.chosen_drive() else { return false };
        let typed = self.typed.trim();
        !typed.is_empty() && d.confirm_words().iter().any(|w| w.eq_ignore_ascii_case(typed))
    }

    pub fn refusal(&self) -> Option<Refusal> {
        let d = self.chosen_drive()?;
        plan::check(d, self.need()).err()
    }

    pub fn busy(&self) -> bool {
        matches!(self.step, Step::Downloading { .. } | Step::Writing { .. })
    }

    pub fn poll(&mut self, ctx: &egui::Context, open: bool) {
        while let Ok(e) = self.events.1.try_recv() {
            match e {
                Event::Release(r) => {
                    self.release = Some(r);
                    self.asking = false;
                }
                Event::Progress(done, total) => self.step = Step::Downloading { done, total },
                Event::Fetched(Ok((path, unpacked))) => {
                    self.image = Some(path);
                    self.unpacked = Some(unpacked).filter(|n| *n > 0);
                    self.step = Step::Choosing;
                    self.listed = None;
                }
                Event::Fetched(Err(e)) => self.step = Step::Failed(e),
                Event::Drives(d) => {
                    self.drives = d;
                    self.listing = false;
                    self.listed = Some(Instant::now());
                }
                Event::Write(phase, done, total) => {
                    if matches!(self.step, Step::Writing { .. }) {
                        self.step = Step::Writing { phase, done, total };
                    }
                }
                Event::Wrote(Ok(v)) => {
                    self.step = Step::Done(v);
                    self.forget_download();
                }
                Event::Wrote(Err(e)) => self.step = Step::Failed(e),
            }
        }
        if !self.enabled || !open {
            return;
        }
        if self.release.is_none() && !self.asking && self.available().is_none() {
            self.ask(ctx);
        }
        let choosing = matches!(self.step, Step::Choosing | Step::Confirm);
        if choosing && !self.listing && self.listed.is_none_or(|t| t.elapsed() >= REFRESH) {
            self.listing = true;
            let tx = self.events.0.clone();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(Event::Drives(os::drives()));
                ctx.request_repaint();
            });
        }
        if choosing || self.busy() {
            ctx.request_repaint_after(REFRESH);
        }
    }

    fn ask(&mut self, ctx: &egui::Context) {
        self.asking = true;
        let tx = self.events.0.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let cache = crate::install::cache();
            let found = egui_bench::update::latest(crate::catalog::SUITE.repo, Some(&cache))
                .map(|r| fetch::pick(&r));
            let _ = tx.send(Event::Release(found));
            ctx.request_repaint();
        });
    }

    pub fn retry_release(&mut self) {
        self.release = None;
    }

    pub fn start_download(&mut self, ctx: &egui::Context) {
        let Some(image) = self.latest().cloned() else { return };
        let dir = fetch::cache();
        let left = image.bytes.saturating_sub(
            std::fs::metadata(fetch::part_path(&dir, &image.name)).map(|m| m.len()).unwrap_or(0),
        );
        if let Err(e) = plan::space_verdict(plan::free_space(&dir), left) {
            self.step = Step::Failed(e);
            return;
        }
        self.stop.store(false, Ordering::SeqCst);
        self.step = Step::Downloading { done: 0, total: image.bytes };
        let tx = self.events.0.clone();
        let stop = self.stop.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = (|| {
                let sha = fetch::expected_sum(&image)?;
                let job = fetch::Job {
                    url: &image.url,
                    dir: &dir,
                    name: &image.name,
                    bytes: image.bytes,
                    sha256: &sha,
                };
                let mut last = Instant::now();
                let path = fetch::download(&job, &|| stop.load(Ordering::SeqCst), &mut |d, t| {
                    if last.elapsed() > Duration::from_millis(150) {
                        last = Instant::now();
                        let _ = tx.send(Event::Progress(d, t));
                        ctx.request_repaint();
                    }
                })?;
                let unpacked = fetch::unpacked_size(&path).unwrap_or(0);
                Ok((path, unpacked))
            })();
            let _ = tx.send(Event::Fetched(result));
            ctx.request_repaint();
        });
    }

    pub fn use_file(&mut self) {
        let path = PathBuf::from(self.file_text.trim().trim_matches('"'));
        if !path.is_file() {
            self.step = Step::Failed(format!("{} is not a file", path.display()));
            return;
        }
        let unpacked = if path.extension().is_some_and(|e| e == "zst") {
            fetch::unpacked_size(&path).unwrap_or(0)
        } else {
            std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0)
        };
        self.image = Some(path);
        self.unpacked = Some(unpacked).filter(|n| *n > 0);
        self.step = Step::Choosing;
        self.listed = None;
    }

    pub fn stop_now(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    pub fn choose(&mut self, id: &str) {
        self.chosen = Some(id.to_string());
        self.typed.clear();
        self.refused = None;
    }

    pub fn ask_confirm(&mut self) {
        match self.refusal() {
            Some(r) => {
                self.refused = self.chosen_drive().map(|d| r.message(d));
            }
            None => {
                self.refused = None;
                self.typed.clear();
                self.step = Step::Confirm;
            }
        }
    }

    pub fn back(&mut self) {
        self.step = Step::Choosing;
        self.typed.clear();
    }

    pub fn reset(&mut self) {
        self.step = Step::Idle;
        self.image = None;
        self.unpacked = None;
        self.chosen = None;
        self.typed.clear();
        self.refused = None;
    }

    fn forget_download(&mut self) {
        if self.keep || self.source != Source::Release {
            return;
        }
        if let Some(p) = self.image.take().filter(|p| p.starts_with(fetch::cache())) {
            let _ = std::fs::remove_file(p);
        }
    }

    pub fn write(&mut self, ctx: &egui::Context) {
        let (Some(image), Some(drive)) = (self.image.clone(), self.chosen_drive().cloned()) else {
            return;
        };
        if !self.typed_matches() {
            return;
        }
        self.stop.store(false, Ordering::SeqCst);
        self.step = Step::Writing { phase: Phase::Writing, done: 0, total: self.need() };
        let (tx, stop, ctx, need) =
            (self.events.0.clone(), self.stop.clone(), ctx.clone(), self.need());
        std::thread::spawn(move || {
            let result = write_job(&image, &drive, need, &stop, &tx, &ctx);
            let _ = tx.send(Event::Wrote(result));
            ctx.request_repaint();
        });
    }
}

fn write_job(
    image: &std::path::Path,
    drive: &Drive,
    need: u64,
    stop: &Arc<AtomicBool>,
    tx: &Sender<Event>,
    ctx: &egui::Context,
) -> Result<Verified, String> {
    let fresh = os::drives()
        .into_iter()
        .find(|d| d.id == drive.id)
        .ok_or_else(|| format!("{} is no longer plugged in", drive.id))?;
    if fresh.model != drive.model || fresh.size != drive.size {
        return Err(format!("{} changed since you chose it. Choose the stick again", drive.id));
    }
    plan::check(&fresh, need).map_err(|r| r.message(&fresh))?;
    let mut last = Instant::now();
    let mut say = |phase: Phase, done: u64, total: u64| {
        if last.elapsed() > Duration::from_millis(150) {
            last = Instant::now();
            let _ = tx.send(Event::Write(phase, done, total));
            ctx.request_repaint();
        }
    };
    let cancelled = || stop.load(Ordering::SeqCst);
    #[cfg(any(target_os = "macos", windows))]
    {
        os::run_elevated(image, &fresh, &cancelled, &mut say)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let device = os::open_for_write(&fresh.device)?;
        os::write_image(image, device, &cancelled, &mut say).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use plan::{Hold, Volume};

    fn drive(id: &str, size: u64) -> Drive {
        Drive {
            id: id.into(),
            device: format!("/dev/{id}"),
            model: "SanDisk Cruzer".into(),
            size,
            bus: "USB".into(),
            removable: true,
            volumes: vec![Volume {
                mount: "/run/media/me/STICK".into(),
                label: "STICK".into(),
                free: Some(5),
            }],
            holds: Vec::new(),
            users: Vec::new(),
        }
    }

    #[test]
    fn the_write_key_needs_the_drive_name_or_size_typed() {
        let mut s = Stick { enabled: true, ..Stick::default() };
        s.drives = vec![drive("sdb", 16_000_000_000)];
        s.choose("sdb");
        assert!(!s.typed_matches());
        s.typed = "sdc".into();
        assert!(!s.typed_matches());
        s.typed = "SDB".into();
        assert!(s.typed_matches());
        s.typed = "16.0 GB".into();
        assert!(s.typed_matches());
    }

    #[test]
    fn confirming_a_refused_drive_is_stopped_with_the_message() {
        let mut s = Stick { enabled: true, step: Step::Choosing, ..Stick::default() };
        let mut d = drive("sdb", 16_000_000_000);
        d.holds = vec![Hold::Launcher];
        s.drives = vec![d];
        s.choose("sdb");
        s.ask_confirm();
        assert_eq!(s.step, Step::Choosing);
        assert!(s.refused.as_deref().unwrap().contains("running bench suite launcher"));
    }

    #[test]
    fn a_failed_write_never_shows_done() {
        let mut s = Stick { enabled: true, ..Stick::default() };
        s.step = Step::Writing { phase: Phase::Verifying, done: 5, total: 10 };
        s.events.0.send(Event::Wrote(Err("stopped".into()))).unwrap();
        s.poll(&egui::Context::default(), false);
        assert_eq!(s.step, Step::Failed("stopped".into()));
    }

    #[test]
    fn the_secure_boot_fingerprint_matches_the_design_doc() {
        let doc = include_str!("../../docs/design/usb-image.md");
        assert!(doc.contains(KEY_SHA256));
    }

    #[test]
    fn a_kept_download_survives_a_good_write_and_a_dropped_one_does_not() {
        let dir = fetch::cache();
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(format!("test-{}.img.zst", std::process::id()));
        std::fs::write(&file, b"x").unwrap();
        let mut s =
            Stick { enabled: true, keep: true, image: Some(file.clone()), ..Stick::default() };
        s.forget_download();
        assert!(file.exists());
        s.keep = false;
        s.image = Some(file.clone());
        s.forget_download();
        assert!(!file.exists());
    }
}
