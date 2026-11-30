use bench_disks::model::{Registry, Row, short_uuid, size_text};
use egui::Ui;
use egui_bench::prelude::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

pub const TOOLS_DIR_ENV: &str = "BENCH_TOOLS_DIR";
const HELPER: &str = "bench-disks";
const REFRESH: Duration = Duration::from_secs(3);
const FILE_MANAGERS: [&str; 4] = ["pcmanfm-qt", "pcmanfm", "thunar", "nautilus"];

#[derive(Debug, Clone, PartialEq)]
pub enum DiskAct {
    Mount(String),
    MountAt(String, String),
    Unmount(String),
    Writes(String, bool),
    Path(String, String),
    Forget(String),
    Unlock(String, String),
    Tools(Option<String>),
    Open(String),
}

impl DiskAct {
    fn args(&self) -> Vec<String> {
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect();
        match self {
            DiskAct::Mount(u) => v(&["mount", u]),
            DiskAct::MountAt(u, p) => v(&["mount", u, p]),
            DiskAct::Unmount(u) => v(&["unmount", u]),
            DiskAct::Writes(u, on) => v(&["writes", u, if *on { "on" } else { "off" }]),
            DiskAct::Path(u, p) => v(&["path", u, p]),
            DiskAct::Forget(u) => v(&["forget", u]),
            DiskAct::Unlock(u, _) => v(&["unlock", u]),
            DiskAct::Tools(u) => v(&["tools", u.as_deref().unwrap_or("none")]),
            DiskAct::Open(p) => vec![p.clone()],
        }
    }
}

type Done = (Vec<Row>, Option<(String, bool)>);

pub struct Disks {
    pub available: bool,
    pub open: bool,
    pub rows: Vec<Row>,
    pub paths: HashMap<String, (String, String)>,
    pub passphrases: HashMap<String, String>,
    pub helper: Option<PathBuf>,
    pub sent: Vec<DiskAct>,
    pub busy: bool,
    acting: bool,
    listed: Option<Instant>,
    done: (Sender<Done>, Receiver<Done>),
}

impl Default for Disks {
    fn default() -> Self {
        Self {
            available: false,
            open: false,
            rows: Vec::new(),
            paths: HashMap::new(),
            passphrases: HashMap::new(),
            helper: None,
            sent: Vec::new(),
            busy: false,
            acting: false,
            listed: None,
            done: channel(),
        }
    }
}

pub fn page_request() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("bench-suite-page"))
}

pub fn take_page_request(file: Option<&Path>) -> Option<String> {
    let file = file?;
    let text = std::fs::read_to_string(file).ok()?;
    let _ = std::fs::remove_file(file);
    Some(text.trim().to_string())
}

pub fn helper() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|d| d.join(HELPER)).find(|p| p.is_file())
}

pub fn tools_dir() -> Option<String> {
    Registry::load(&Registry::default_path()).ok()?.tools_dir.filter(|d| Path::new(d).is_dir())
}

fn list(helper: &Path) -> Vec<Row> {
    Command::new(helper)
        .args(["list", "--json"])
        .output()
        .ok()
        .and_then(|o| serde_json::from_slice(&o.stdout).ok())
        .unwrap_or_default()
}

fn run(helper: &Path, act: &DiskAct) -> (String, bool) {
    if let DiskAct::Open(path) = act {
        return open_folder(path);
    }
    let mut cmd = Command::new(helper);
    cmd.args(act.args());
    let out = match act {
        DiskAct::Unlock(_, pass) => {
            use std::io::Write;
            let child = cmd
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn();
            child.and_then(|mut c| {
                if let Some(mut stdin) = c.stdin.take() {
                    stdin.write_all(pass.as_bytes())?;
                    stdin.write_all(b"\n")?;
                }
                c.wait_with_output()
            })
        }
        _ => cmd.output(),
    };
    match out {
        Ok(o) if o.status.success() => {
            (String::from_utf8_lossy(&o.stdout).trim().to_string(), false)
        }
        Ok(o) => {
            let e = String::from_utf8_lossy(&o.stderr);
            (e.trim().trim_start_matches("bench-disks: ").to_string(), true)
        }
        Err(e) => (format!("bench-disks would not start: {e}"), true),
    }
}

fn open_folder(path: &str) -> (String, bool) {
    let found = |name: &str| {
        std::env::var_os("PATH")
            .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(name).is_file()))
    };
    let spawned = match FILE_MANAGERS.iter().find(|m| found(m)) {
        Some(m) => Command::new(m).arg(path).spawn(),
        None => Command::new("foot").arg(format!("--working-directory={path}")).spawn(),
    };
    match spawned {
        Ok(_) => (format!("opened {path}"), false),
        Err(e) => (format!("could not open {path}: {e}"), true),
    }
}

impl Disks {
    pub fn new() -> Self {
        let helper = helper();
        Self {
            available: crate::image::seed().is_some() && helper.is_some(),
            helper,
            ..Self::default()
        }
    }

    pub fn poll(&mut self, ctx: &egui::Context) -> Option<(String, bool)> {
        let open = self.open;
        let mut said = None;
        while let Ok((rows, msg)) = self.done.1.try_recv() {
            self.rows = rows;
            self.busy = false;
            self.acting = false;
            if msg.is_some() {
                said = msg;
            }
        }
        let stale = self.listed.is_none_or(|t| t.elapsed() >= REFRESH);
        if open && self.available && !self.busy && stale {
            self.spawn(ctx, None);
        }
        if open && self.available {
            ctx.request_repaint_after(REFRESH);
        }
        said
    }

    fn spawn(&mut self, ctx: &egui::Context, act: Option<DiskAct>) {
        let Some(helper) = self.helper.clone() else {
            if let Some(act) = act {
                self.sent.push(act);
            }
            return;
        };
        self.busy = true;
        self.acting = act.is_some();
        self.listed = Some(Instant::now());
        let tx = self.done.0.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let msg = act.as_ref().map(|a| run(&helper, a));
            let _ = tx.send((list(&helper), msg));
            ctx.request_repaint();
        });
    }

    pub fn apply(&mut self, ctx: &egui::Context, acts: Vec<DiskAct>) {
        for act in acts {
            if let DiskAct::Unlock(uuid, _) = &act {
                self.passphrases.remove(uuid);
            }
            self.spawn(ctx, Some(act));
        }
    }

    pub fn show(&mut self, ui: &mut Ui) -> Vec<DiskAct> {
        let mut acts = Vec::new();
        heading(ui, "disks in this PC");
        note(
            ui,
            "Disks you mount are remembered by their filesystem, with the folder they mount at, \
             and come back by themselves on any PC. Other systems' disks mount read-only until \
             you allow writes.",
            LEGEND,
        );
        ui.add_space(12.0);
        if self.rows.is_empty() {
            let text = if self.busy || self.listed.is_none() {
                "looking for disks"
            } else {
                "no other disks found. Plug one in and it shows here."
            };
            note(ui, text, LEGEND);
        }
        let rows = self.rows.clone();
        for row in &rows {
            self.row(ui, row, &mut acts);
            ui.add_space(10.0);
        }
        acts
    }

    fn row(&mut self, ui: &mut Ui, row: &Row, acts: &mut Vec<DiskAct>) {
        let narrow = ui.available_width() < 560.0;
        egui::Frame::NONE
            .fill(PANEL)
            .stroke(egui::Stroke::new(1.0, ETCH))
            .corner_radius(2)
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let mut facts = vec![];
                if row.size > 0 {
                    facts.push(size_text(row.size));
                }
                if !row.fstype.is_empty() {
                    facts.push(row.fstype.clone());
                }
                facts.push(short_uuid(&row.uuid));
                if !row.label.is_empty() && !row.model.is_empty() {
                    facts.push(row.model.clone());
                }
                Line::new().value(row.name()).elided(ui);
                Line::new().note(facts.join("  ")).tint(LEGEND).wrapped(ui);
                let tint = if row.dirty || row.note.is_some() || row.mounted_ro {
                    WARN
                } else if row.mountpoint.is_some() {
                    OK
                } else {
                    LEGEND
                };
                Line::new().note(row.state()).tint(tint).wrapped(ui);
                if row.tools {
                    Line::new().note("tool data is kept on this disk").tint(TRACE).wrapped(ui);
                }
                ui.add_space(8.0);
                if row.locked {
                    self.unlock_row(ui, row, acts);
                    return;
                }
                if row.supported && row.present {
                    self.path_row(ui, row, acts, narrow);
                    ui.add_space(6.0);
                }
                ui.horizontal_wrapped(|ui| self.buttons(ui, row, acts));
            });
    }

    fn unlock_row(&mut self, ui: &mut Ui, row: &Row, acts: &mut Vec<DiskAct>) {
        let pass = self.passphrases.entry(row.uuid.clone()).or_default();
        ui.label(legend("passphrase"));
        let r = egui_bench::form::secret(ui, pass);
        let go =
            ui.add(Key::new("unlock").solid(READOUT).enabled(!pass.is_empty() && !self.acting));
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (go.clicked() || enter) && !pass.is_empty() {
            acts.push(DiskAct::Unlock(row.uuid.clone(), pass.clone()));
        }
    }

    fn path_row(&mut self, ui: &mut Ui, row: &Row, acts: &mut Vec<DiskAct>, narrow: bool) {
        let recorded = row.path.clone().or_else(|| row.mountpoint.clone()).unwrap_or_default();
        let entry = self
            .paths
            .entry(row.uuid.clone())
            .or_insert_with(|| (recorded.clone(), recorded.clone()));
        if entry.0 != recorded {
            *entry = (recorded.clone(), recorded.clone());
        }
        let text = &mut entry.1;
        let changed = *text != recorded && row.known && !text.trim().is_empty();
        ui.label(legend("folder"));
        let hint = if row.known { "where it mounts" } else { "default under /media/bench" };
        let reserve = if changed && !narrow { 90.0 } else { 0.0 };
        let r = egui_bench::form::field_then(ui, text, hint, reserve, |_| {});
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if changed {
            let save = ui.add(Key::new("move here").outline(READOUT).enabled(!self.acting));
            if save.clicked() || enter {
                acts.push(DiskAct::Path(row.uuid.clone(), text.trim().to_string()));
            }
        }
    }

    fn buttons(&mut self, ui: &mut Ui, row: &Row, acts: &mut Vec<DiskAct>) {
        let idle = !self.acting;
        let uuid = row.uuid.clone();
        if row.present && row.supported {
            match &row.mountpoint {
                Some(m) => {
                    if ui.add(Key::new("unmount").outline(VALUE).enabled(idle)).clicked() {
                        acts.push(DiskAct::Unmount(uuid.clone()));
                    }
                    if ui.add(Key::new("open").outline(VALUE)).clicked() {
                        acts.push(DiskAct::Open(m.clone()));
                    }
                }
                None => {
                    if ui.add(Key::new("mount").solid(READOUT).enabled(idle)).clicked() {
                        let typed = self.paths.get(&uuid).map(|(_, p)| p.trim().to_string());
                        let recorded = row.path.clone().unwrap_or_default();
                        let moved = typed.filter(|p| !p.is_empty() && *p != recorded);
                        match moved {
                            Some(p) if row.known => {
                                acts.push(DiskAct::Path(uuid.clone(), p));
                                acts.push(DiskAct::Mount(uuid.clone()));
                            }
                            Some(p) => acts.push(DiskAct::MountAt(uuid.clone(), p)),
                            None => acts.push(DiskAct::Mount(uuid.clone())),
                        }
                    }
                }
            }
            let blocked = row.dirty && row.mounted_ro && row.mountpoint.is_some();
            if blocked {
                ui.add(Key::new("allow writes: needs a clean disk").outline(LEGEND).enabled(false))
                    .on_disabled_hover_text(
                        "writes stay off until the disk is shut down cleanly in its own system",
                    );
            } else if toggle(ui, "allow writes", row.writable).clicked() && idle {
                acts.push(DiskAct::Writes(uuid.clone(), !row.writable));
            }
            let can_hold_tools = row.mountpoint.is_some() && !row.mounted_ro;
            if row.tools {
                if ui
                    .add(Key::new("stop using for tool data").outline(VALUE).enabled(idle))
                    .clicked()
                {
                    acts.push(DiskAct::Tools(None));
                }
            } else if can_hold_tools
                && ui
                    .add(Key::new("use this disk for tool data").outline(VALUE).enabled(idle))
                    .clicked()
            {
                acts.push(DiskAct::Tools(Some(uuid.clone())));
            }
        }
        if row.known && ui.add(Key::new("forget").outline(FAULT).enabled(idle)).clicked() {
            self.paths.remove(&uuid);
            acts.push(DiskAct::Forget(uuid));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_actions_call_the_helper_with_plain_arguments() {
        assert_eq!(DiskAct::Writes("u".into(), true).args(), ["writes", "u", "on"]);
        assert_eq!(DiskAct::Tools(None).args(), ["tools", "none"]);
        assert_eq!(DiskAct::Unlock("u".into(), "secret".into()).args(), ["unlock", "u"]);
    }
}
