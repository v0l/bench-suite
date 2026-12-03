use super::plan::{self, Drive};
use super::writer::Phase;
use super::{DOCS, KEY_SHA256, Source, Step, Stick, os};
use crate::machine::{disk_size, size_text};
use egui::Ui;
use egui_bench::prelude::*;

const STAGES: [&str; 4] = ["image", "drive", "confirm", "write"];

impl Stick {
    pub fn show(&mut self, ui: &mut Ui) {
        if !self.enabled {
            return;
        }
        let ctx = ui.ctx().clone();
        let (at, tint) = match &self.step {
            Step::Idle | Step::Downloading { .. } => (Some(0), TRACE),
            Step::Choosing => (Some(1), TRACE),
            Step::Confirm => (Some(2), WARN),
            Step::Writing { .. } => (Some(3), WARN),
            Step::Done(_) => (Some(4), OK),
            Step::Failed(_) => (Some(3), FAULT),
        };
        card(
            ui,
            Some(tint),
            |ui| {
                Line::new().legend("make a bootable usb stick").show(ui);
            },
            |ui| {
                if let Some(why) = self.available() {
                    self.unsupported(ui, why);
                    return;
                }
                stage_rail(ui, &STAGES, at, tint, 20.0, false);
                ui.add_space(6.0);
                match self.step.clone() {
                    Step::Idle => self.pick_image(ui, &ctx),
                    Step::Downloading { done, total } => self.downloading(ui, done, total),
                    Step::Choosing => self.pick_drive(ui, &ctx),
                    Step::Confirm => self.confirm(ui, &ctx),
                    Step::Writing { phase, done, total } => self.writing(ui, phase, done, total),
                    Step::Done(v) => self.done(ui, &v),
                    Step::Failed(e) => self.failed(ui, &e),
                }
            },
        );
    }

    fn unsupported(&mut self, ui: &mut Ui, why: &str) {
        Line::new().note(why).size(11.0).wrapped(ui);
        let page = self.latest().map(|i| i.page.clone());
        let url =
            page.unwrap_or_else(|| "https://github.com/v0l/bench-suite/releases/latest".into());
        ui.add_space(4.0);
        if ui.add(Key::new("download page").outline(VALUE)).clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(url));
        }
    }

    fn pick_image(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        Line::new()
            .note("Writes the bench suite system to a USB stick, so any PC can start from it. Everything on the stick is erased.")
            .size(11.0)
            .wrapped(ui);
        ui.add_space(6.0);
        let mut source = self.source.clone();
        ui.horizontal_wrapped(|ui| {
            for (s, label) in [(Source::Release, "latest release"), (Source::File, "a file I have")]
            {
                let on = source == s;
                let key =
                    if on { Key::new(label).solid(TRACE) } else { Key::new(label).outline(VALUE) };
                if ui.add(key).clicked() {
                    source = s;
                }
            }
        });
        self.source = source;
        ui.add_space(6.0);
        match self.source {
            Source::Release => self.release_row(ui, ctx),
            Source::File => self.file_row(ui),
        }
    }

    fn release_row(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        match self.release.clone() {
            None => {
                Line::new().note("asking GitHub for the latest release").size(11.0).wrapped(ui);
            }
            Some(Err(e)) => {
                Line::new().value(e).tint(FAULT).size(11.0).wrapped(ui);
                if ui.add(Key::new("try again").outline(VALUE)).clicked() {
                    self.retry_release();
                }
            }
            Some(Ok(None)) => {
                Line::new()
                    .note("The latest release has no USB image attached yet. Use a file you already have, or try again later.")
                    .size(11.0)
                    .wrapped(ui);
                if ui.add(Key::new("check again").outline(VALUE)).clicked() {
                    self.retry_release();
                }
            }
            Some(Ok(Some(image))) => {
                Line::new().legend("release").hanging(
                    ui,
                    LABEL_W + 8.0,
                    Line::new().value(image.tag.clone()).size(11.0),
                );
                Line::new().legend("download").hanging(
                    ui,
                    LABEL_W + 8.0,
                    Line::new().measured(size_text(image.bytes)).size(11.0),
                );
                let dir = super::fetch::cache();
                let free = plan::free_space(&dir);
                let unpacked = self
                    .unpacked
                    .map(size_text)
                    .unwrap_or_else(|| "read after the download".into());
                Line::new().legend("unpacked").hanging(
                    ui,
                    LABEL_W + 8.0,
                    Line::new().measured(unpacked).size(11.0),
                );
                if let Some(f) = free {
                    Line::new().legend("free here").hanging(
                        ui,
                        LABEL_W + 8.0,
                        Line::new().measured(size_text(f)).size(11.0),
                    );
                }
                let fits = plan::space_verdict(free, image.bytes);
                if let Err(e) = &fits {
                    Line::new().value(e.clone()).tint(FAULT).size(11.0).wrapped(ui);
                }
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.add(Key::new("download").solid(TRACE).enabled(fits.is_ok())).clicked() {
                        self.start_download(ctx);
                    }
                    ui.checkbox(&mut self.keep, "keep the file after writing");
                });
            }
        }
    }

    fn file_row(&mut self, ui: &mut Ui) {
        Line::new().note("Path to a .img or .img.zst file").size(11.0).wrapped(ui);
        field(ui, &mut self.file_text, "/path/to/bench-suite-usb.img.zst");
        ui.add_space(6.0);
        let ready = !self.file_text.trim().is_empty();
        if ui.add(Key::new("use this file").solid(TRACE).enabled(ready)).clicked() {
            self.use_file();
        }
    }

    fn downloading(&mut self, ui: &mut Ui, done: u64, total: u64) {
        let said = format!("{} of {}", size_text(done), size_text(total));
        progress(ui, "download", done as f32, Some(total as f32), &said);
        ui.add_space(6.0);
        Line::new()
            .note("It continues from here if it stops, and is checked against its published sha256 before it is used.")
            .size(10.5)
            .wrapped(ui);
        ui.add_space(4.0);
        if ui.add(Key::new("stop").outline(WARN)).clicked() {
            self.stop_now();
        }
    }

    fn pick_drive(&mut self, ui: &mut Ui, _ctx: &egui::Context) {
        let need = self.need();
        Line::new().legend("image").hanging(
            ui,
            LABEL_W + 8.0,
            Line::new().value(self.image_name()).size(11.0),
        );
        ui.add_space(4.0);
        let drives = self.drives.clone();
        let shown = plan::offered(&drives, need);
        if shown.is_empty() {
            Line::new().note(plan::why_none(&drives, need)).size(11.0).wrapped(ui);
        }
        for d in shown {
            self.drive_row(ui, d);
            ui.add_space(4.0);
        }
        if let Some(r) = self.refused.clone() {
            Line::new().value(r).tint(FAULT).size(11.0).wrapped(ui);
            ui.add_space(4.0);
        }
        Line::new().note(os::privilege_note()).size(10.5).wrapped(ui);
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if ui.add(Key::new("back").outline(VALUE)).clicked() {
                self.reset();
            }
            if ui
                .add(Key::new("continue").solid(WARN).enabled(self.chosen_drive().is_some()))
                .clicked()
            {
                self.ask_confirm();
            }
        });
    }

    fn image_name(&self) -> String {
        self.image
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    fn drive_row(&mut self, ui: &mut Ui, d: &Drive) {
        let chosen = self.chosen.as_deref() == Some(d.id.as_str());
        let rail = if chosen { WARN } else { ETCH };
        let fill = if chosen { BAND } else { WELL };
        let mut pick = false;
        let block = rail_block(ui, rail, fill, |ui| {
            ui.set_width(ui.available_width());
            Line::new().value(d.model.clone()).size(12.0).wrapped(ui);
            Line::new()
                .measured(format!("{}, {}, {}", disk_size(d.size), d.bus, d.id))
                .size(11.0)
                .wrapped(ui);
            if d.volumes.is_empty() {
                Line::new().note("no mounted volumes").size(10.5).wrapped(ui);
            }
            for v in &d.volumes {
                let name = if v.label.is_empty() {
                    v.mount.clone()
                } else {
                    format!("{} at {}", v.label, v.mount)
                };
                let free = v.free.map(|f| format!(", {} free", size_text(f))).unwrap_or_default();
                Line::new().note(format!("{name}{free}")).size(10.5).wrapped(ui);
            }
            if !d.users.is_empty() {
                Line::new()
                    .value(format!("in use by {}", d.users.join(", ")))
                    .tint(WARN)
                    .size(10.5)
                    .wrapped(ui);
            }
        });
        let r = block.response.interact(egui::Sense::click());
        pick |= r.clicked();
        if pick {
            self.choose(&d.id);
        }
    }

    fn confirm(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let Some(d) = self.chosen_drive().cloned() else {
            self.back();
            return;
        };
        rail_block(ui, FAULT, WELL, |ui| {
            ui.set_width(ui.available_width());
            Line::new().value("This erases the drive").tint(FAULT).size(12.0).wrapped(ui);
            Line::new().value(d.model.clone()).size(12.0).wrapped(ui);
            Line::new()
                .measured(format!("{}, {}, {}", disk_size(d.size), d.bus, d.id))
                .size(11.0)
                .wrapped(ui);
            Line::new().note(d.erase_summary()).size(11.0).wrapped(ui);
        });
        ui.add_space(6.0);
        let words = d.confirm_words();
        Line::new()
            .note(format!("Type {} or {} to unlock the write key.", words[0], words[1]))
            .size(11.0)
            .wrapped(ui);
        field(ui, &mut self.typed, &words[0]);
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if ui.add(Key::new("back").outline(VALUE)).clicked() {
                self.back();
            }
            if ui.add(Key::new("write").solid(FAULT).enabled(self.typed_matches())).clicked() {
                self.write(ctx);
            }
        });
    }

    fn writing(&mut self, ui: &mut Ui, phase: Phase, done: u64, total: u64) {
        let (label, said) = match phase {
            Phase::Writing => ("writing", format!("{} of {}", size_text(done), size_text(total))),
            Phase::Verifying => {
                ("reading back", format!("{} of {}", size_text(done), size_text(total)))
            }
        };
        progress(ui, label, done as f32, Some(total as f32), &said);
        ui.add_space(6.0);
        Line::new()
            .note("Do not unplug the stick. It is called verified only after it has been read back and compared.")
            .size(10.5)
            .wrapped(ui);
        ui.add_space(4.0);
        if ui.add(Key::new("stop").outline(WARN)).clicked() {
            self.stop_now();
        }
    }

    fn done(&mut self, ui: &mut Ui, v: &super::writer::Verified) {
        status(ui, true, "verified: the stick was read back and matches the image");
        Line::new().legend("sha256").hanging(
            ui,
            LABEL_W + 8.0,
            Line::new().measured(short(&v.sha256)).size(11.0),
        );
        ui.add_space(6.0);
        Line::new().value("Next").size(11.0).wrapped(ui);
        Line::new()
            .note("1. Plug the stick into the other PC, restart and open its boot menu (often F12, F11, F8, Esc or Option), then pick the stick.")
            .size(11.0)
            .wrapped(ui);
        Line::new()
            .note(format!("2. With Secure Boot on, enrol the key once: Enroll key from disk, BENCH_EFI, EFI, BOOT, bench-suite.der. Check that the SHA256 fingerprint reads {KEY_SHA256}."))
            .size(11.0)
            .wrapped(ui);
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if ui.add(Key::new("open the docs page").outline(TRACE)).clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(DOCS));
            }
            if ui.add(Key::new("make another").outline(VALUE)).clicked() {
                self.reset();
            }
        });
    }

    fn failed(&mut self, ui: &mut Ui, e: &str) {
        status(ui, false, "not done");
        Line::new().value(e.to_string()).tint(FAULT).size(11.0).wrapped(ui);
        ui.add_space(4.0);
        Line::new()
            .note("Nothing here counts as written. If a write was running, the stick holds a partial image: write it again before using it.")
            .size(10.5)
            .wrapped(ui);
        ui.add_space(6.0);
        if ui.add(Key::new("start over").outline(VALUE)).clicked() {
            self.reset();
        }
    }
}

fn short(sum: &str) -> String {
    if sum.len() > 24 {
        format!("{}...{}", &sum[..12], &sum[sum.len() - 12..])
    } else {
        sum.to_string()
    }
}
