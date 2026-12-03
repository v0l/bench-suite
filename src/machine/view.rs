use super::gpu::{Device, Verdict};
use super::{Facts, Gpus, Report, System, size_text};
use egui::{Color32, Ui};
use egui_bench::prelude::*;
use std::time::{Duration, Instant};

const TWO_COLUMNS: f32 = 760.0;
const COPIED_FOR: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SystemAct {
    Copy,
    OpenDisks,
}

impl System {
    pub fn report(&self, launcher_gpu: &str) -> String {
        let empty = Facts::default();
        Report {
            facts: self.facts.as_ref().unwrap_or(&empty),
            gpus: self.gpus.as_ref(),
            launcher_gpu,
        }
        .text()
    }

    pub fn show(&mut self, ui: &mut Ui, disks_tab: bool) -> Vec<SystemAct> {
        let mut acts = Vec::new();
        let copied = self.copied.is_some_and(|t| t.elapsed() < COPIED_FOR);
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = if copied { "copied" } else { "copy as text" };
                if ui.add(Key::new(label).outline(VALUE).enabled(self.facts.is_some())).clicked() {
                    acts.push(SystemAct::Copy);
                    self.copied = Some(Instant::now());
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    heading(ui, "this machine");
                });
            });
        });
        ui.add_space(4.0);
        let summary = self.gpus.as_ref().map(Gpus::summary);
        match &summary {
            Some(s) if s == "no usable GPU" => {
                note(ui, "The GPU tools will run on the CPU here.", WARN)
            }
            Some(s) => {
                Line::new().legend("gpu apps use").measured(s.clone()).size(11.0).wrapped(ui);
            }
            None => {
                Line::new().note("looking for GPUs").wrapped(ui);
            }
        }
        ui.add_space(10.0);
        let Some(facts) = self.facts.clone() else {
            note(ui, "reading this machine", LEGEND);
            return acts;
        };
        self.gpu_card(ui);
        ui.add_space(8.0);
        let two = ui.available_width() >= TWO_COLUMNS;
        let pair = |ui: &mut Ui, a: &mut dyn FnMut(&mut Ui), b: &mut dyn FnMut(&mut Ui)| {
            if two {
                ui.columns(2, |c| {
                    a(&mut c[0]);
                    b(&mut c[1]);
                });
            } else {
                a(ui);
                ui.add_space(8.0);
                b(ui);
            }
        };
        pair(ui, &mut |ui| cpu_card(ui, &facts), &mut |ui| ram_card(ui, &facts));
        ui.add_space(8.0);
        self.stick.show(ui);
        ui.add_space(8.0);
        pair(ui, &mut |ui| net_card(ui, &facts), &mut |ui| {
            if disks_card(ui, &facts, disks_tab) {
                acts.push(SystemAct::OpenDisks);
            }
        });
        acts
    }

    fn gpu_card(&self, ui: &mut Ui) {
        let Some(gpus) = &self.gpus else {
            section(ui, "gpu", "as the apps see it", |ui| {
                note(ui, "asking CUDA and wgpu", LEGEND);
            });
            return;
        };
        let devices = gpus.devices();
        let rail = if devices.iter().any(|d| d.verdict.usable()) { OK } else { WARN };
        card(
            ui,
            Some(rail),
            |ui| {
                Line::new().legend("gpu").show(ui);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    Line::new().note("as the apps see it").size(10.5).elided(ui);
                });
            },
            |ui| {
                for (i, d) in devices.iter().enumerate() {
                    if i > 0 {
                        ui.add_space(6.0);
                    }
                    device(ui, d);
                }
                ui.add_space(6.0);
                for (k, v) in gpus.stack() {
                    let tint = if k == "boot entry" && gpus.safe_graphics() { WARN } else { VALUE };
                    Line::new().legend(k).hanging(
                        ui,
                        LABEL_W + 8.0,
                        Line::new().value(v).tint(tint).size(11.0),
                    );
                }
            },
        );
    }
}

fn verdict_tint(v: &Verdict) -> Color32 {
    match v {
        Verdict::Cuda | Verdict::Wgpu(_) => OK,
        Verdict::None(_) => WARN,
        Verdict::WgpuSpare(_) | Verdict::CoveredByCuda => LEGEND,
    }
}

fn device(ui: &mut Ui, d: &Device) {
    Line::new().value(d.name.clone()).size(12.0).wrapped(ui);
    for (k, v) in &d.facts {
        reading(ui, k, v.clone());
    }
    status_line(ui, &d.verdict);
}

fn status_line(ui: &mut Ui, v: &Verdict) {
    let tint = verdict_tint(v);
    if v.usable() {
        status(ui, true, &v.text());
    } else {
        Line::new().note(v.text()).tint(tint).size(11.0).wrapped(ui);
    }
}

fn cpu_card(ui: &mut Ui, f: &Facts) {
    section(ui, "cpu", "", |ui| {
        Line::new().value(f.cpu.model.clone()).size(12.0).wrapped(ui);
        reading(ui, "cores", f.cpu.cores_text());
        if let Some(c) = f.cpu.clock_text() {
            reading(ui, "clock", c);
        }
        let features = if f.cpu.features.is_empty() {
            "none listed".into()
        } else {
            f.cpu.features.join(", ")
        };
        reading(ui, "features", features);
        if let Some(l) = f.cpu.load {
            meter(ui, "load", l / 100.0, format!("{l:.0}%"));
        }
    });
}

fn meter(ui: &mut Ui, label: &str, fraction: f32, said: String) {
    Line::new().legend(label).hanging(ui, LABEL_W + 8.0, Line::new().measured(said).size(11.0));
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(egui::vec2(w, 6.0), egui::Sense::hover());
    bar(ui.painter(), r, fraction, TRACE);
}

fn ram_card(ui: &mut Ui, f: &Facts) {
    section(ui, "ram", "", |ui| {
        let r = &f.ram;
        reading(ui, "total", size_text(r.total));
        if r.total > 0 {
            let used = r.total.saturating_sub(r.available);
            meter(
                ui,
                "in use",
                used as f32 / r.total as f32,
                format!("{} used, {} free", size_text(used), size_text(r.available)),
            );
        }
        reading(ui, "swap", r.swap_text());
        reading(ui, "zram", r.zram_text());
    });
}

fn net_card(ui: &mut Ui, f: &Facts) {
    section(ui, "net", "", |ui| {
        if f.net.is_empty() {
            note(ui, "no network hardware found", LEGEND);
        }
        for (i, n) in f.net.iter().enumerate() {
            if i > 0 {
                ui.add_space(4.0);
            }
            let tint = if n.up { OK } else { LEGEND };
            Line::new()
                .value(n.name.clone())
                .size(11.0)
                .gap(8.0)
                .note(format!("{}, {}", n.kind(), n.link_text()))
                .tint(tint)
                .wrapped(ui);
            if !n.addresses.is_empty() {
                Line::new().measured(n.addresses.join("  ")).size(10.5).wrapped(ui);
            }
        }
    });
}

fn disks_card(ui: &mut Ui, f: &Facts, disks_tab: bool) -> bool {
    let mut open = false;
    section(ui, "disks", "", |ui| {
        for (i, d) in f.disks.iter().enumerate() {
            if i > 0 {
                ui.add_space(4.0);
            }
            Line::new().value(d.model.clone()).size(11.0).gap(8.0).note(d.summary()).wrapped(ui);
            let mounts =
                if d.mounts.is_empty() { "not mounted".into() } else { d.mounts.join("  ") };
            Line::new().note(format!("{}: {mounts}", d.name)).size(10.5).wrapped(ui);
        }
        if disks_tab {
            ui.add_space(4.0);
            open = ui.add(Key::new("mount and unmount in disks").outline(VALUE)).clicked();
        }
    });
    open
}
