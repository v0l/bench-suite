use crate::app::{Act, Filter, Hub, Slot, file_label};
use crate::catalog::{Group, SUITE, Target, Tool};
use crate::skills::{self, How, Placed};
use crate::{install, source};
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Color32, CornerRadius, FontId, Id, ImageSource, Pos2, Rect, Response, Sense, Stroke,
    StrokeKind, Ui, Vec2, pos2, vec2,
};
use egui_bench::prelude::*;
use egui_bench::update::{Install, State};
use std::path::Path;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Tools,
    Agent,
    Disks,
    System,
}

const PAGE: f32 = 20.0;
const GAP: f32 = 12.0;
const CARD_MIN_W: f32 = 320.0;
const CARD_H: f32 = 172.0;
const BAY_GAP: f32 = 20.0;
const HEAD_H: f32 = 28.0;
const PAD: f32 = 16.0;
const ICON: f32 = 48.0;
const KEY_H: f32 = 30.0;
const R: CornerRadius = CornerRadius::same(2);

pub fn icon(tool: &Tool) -> ImageSource<'static> {
    match tool.name {
        "gcad" => egui::include_image!("../assets/icons/gcad.svg"),
        "agentee" => egui::include_image!("../assets/icons/agentee.svg"),
        "antenna-toolbox" => egui::include_image!("../assets/icons/antenna-toolbox.svg"),
        "printfarm" => egui::include_image!("../assets/icons/printfarm.svg"),
        "thermview" => egui::include_image!("../assets/icons/thermview.svg"),
        "battery-control" => egui::include_image!("../assets/icons/battery-control.svg"),
        "cycler" => egui::include_image!("../assets/icons/cycler.svg"),
        "calcbench" => egui::include_image!("../assets/icons/calcbench.svg"),
        "cambench" => egui::include_image!("../assets/icons/cambench.svg"),
        "inference-bench" => egui::include_image!("../assets/icons/inference-bench.svg"),
        "testbench" => egui::include_image!("../assets/icons/testbench.svg"),
        "waveshark" => egui::include_image!("../assets/icons/waveshark.svg"),
        "radio_tool" => egui::include_image!("../assets/icons/radio_tool.svg"),
        "agentbench" => egui::include_image!("../assets/icons/agentbench.svg"),
        "mailbench" => egui::include_image!("../assets/icons/mailbench.svg"),
        "inverterbench" => egui::include_image!("../assets/icons/inverterbench.svg"),
        "vehiclebench" => egui::include_image!("../assets/icons/vehiclebench.svg"),
        "ngrind" => egui::include_image!("../assets/icons/ngrind.svg"),
        "coldbench" => egui::include_image!("../assets/icons/coldbench.svg"),
        _ => egui::include_image!("../assets/icons/bench-suite.svg"),
    }
}

impl eframe::App for Hub {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.reap(&ctx);
        self.retry_when_online(&ctx);
        self.agent.poll();
        if let Some(said) = self.disks.poll(&ctx) {
            self.status = Some(said);
        }
        if self.disks.available
            && crate::disks::take_page_request(crate::disks::page_request().as_deref()).as_deref()
                == Some("disks")
        {
            self.agent.open = false;
            self.reader.open = None;
            self.disks.open = true;
            self.system.open = false;
        }
        self.system.poll(&ctx);
        self.dropped(&ctx);
        let mut acts = Vec::new();
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F))
            && let Some(id) = ctx.data(|d| d.get_temp::<Id>(search_id()))
        {
            ctx.memory_mut(|m| m.request_focus(id));
        }
        egui::Panel::top("header")
            .frame(egui::Frame::NONE.fill(CHASSIS).inner_margin(egui::Margin::symmetric(20, 12)))
            .show(ui, |ui| self.header(ui, &mut acts));
        if self.suite_banner_wanted() {
            egui::Panel::top("suite")
                .frame(egui::Frame::NONE.fill(PANEL).inner_margin(egui::Margin::symmetric(20, 8)))
                .show(ui, |ui| self.suite_banner(ui, &mut acts));
        }
        egui::CentralPanel::no_frame().show(ui, |ui| {
            let r = ui.max_rect();
            ui.painter().rect_filled(r, 0.0, CHASSIS);
            rule(ui, r.left_top(), r.right_top());
            if self.reader.open.is_some() {
                self.page_view(ui, &mut acts);
                return;
            }
            if self.agent.open {
                self.agent.show(ui);
                return;
            }
            if self.disks.open {
                let mut disk_acts = Vec::new();
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    egui::Frame::NONE
                        .inner_margin(egui::Margin::symmetric(PAGE as i8, 16))
                        .show(ui, |ui| disk_acts = self.disks.show(ui));
                });
                self.disks.apply(&ctx, disk_acts);
                return;
            }
            if self.system.open {
                let mut system_acts = Vec::new();
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    egui::Frame::NONE
                        .inner_margin(egui::Margin::symmetric(PAGE as i8, 16))
                        .show(ui, |ui| system_acts = self.system.show(ui, self.disks.available));
                });
                self.system_acts(&ctx, system_acts);
                return;
            }
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                egui::Frame::NONE
                    .inner_margin(egui::Margin::symmetric(PAGE as i8, 16))
                    .show(ui, |ui| self.body(ui, &mut acts));
            });
        });
        self.toast(&ctx);
        crate::image::announce_first_frame();
        self.confirm_removal(&ctx, &mut acts);
        self.settings(&ctx, &mut acts);
        self.apply(&ctx, acts);
        agent_ui::serve(self, &ctx);
        self.browse(&ctx);
        self.drop_overlay(&ctx);
        let live = self.slots.iter().any(|s| !s.running.is_empty() || s.updater.busy())
            || self.suite.busy()
            || self.agent.live()
            || self.agent.needs_you();
        if live {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.save_recent(storage);
    }
}

impl Hub {
    fn header(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        let checking = self.checking();
        if ui.available_width() < 640.0 {
            self.narrow_header(ui, acts, checking);
            return;
        }
        ui.horizontal(|ui| {
            ui.add(egui::Image::new(icon(&SUITE)).fit_to_exact_size(Vec2::splat(26.0)));
            ui.add_space(4.0);
            let mut job = LayoutJob::default();
            job.append("BENCH SUITE", 0.0, tracked(legend_font(16.0), VALUE, 2.0));
            job.append(env!("CARGO_PKG_VERSION"), 10.0, face(figure(12.0), LEGEND));
            ui.label(job);
            ui.add_space(28.0);
            self.page_tabs(ui);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = if checking { "checking" } else { "check for updates" };
                let target = self.target.map(Target::label).unwrap_or("no published build");
                let r = ui.add(Key::new(label).outline(VALUE).enabled(!checking)).on_hover_text(
                    format!(
                        "ask GitHub for the newest release of every tool\ninstalling for {target}"
                    ),
                );
                if r.clicked() {
                    acts.push(Act::Check);
                }
                if ui.add(Key::new("settings").outline(VALUE)).clicked() {
                    acts.push(Act::Settings);
                }
                ui.add_space(8.0);
                let (note, tint) = self.header_note();
                let needs = if self.offline() { 340.0 } else { 560.0 };
                if ui.available_width() > needs {
                    Line::new().note(note).tint(tint).show(ui);
                    ui.add_space(8.0);
                }
                let room = (ui.available_width() - 16.0).min(240.0);
                if room < 120.0 || self.agent.open || self.disks.open || self.system.open {
                    return;
                }
                ui.scope(|ui| {
                    ui.set_width(room);
                    let r = egui_bench::form::field(ui, &mut self.search, "search tools");
                    let id = r.id;
                    ui.ctx().data_mut(|d| d.insert_temp(search_id(), id));
                    if r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        self.search.clear();
                    }
                });
            });
        });
    }

    fn narrow_header(&mut self, ui: &mut Ui, acts: &mut Vec<Act>, checking: bool) {
        ui.horizontal(|ui| {
            ui.add(egui::Image::new(icon(&SUITE)).fit_to_exact_size(Vec2::splat(26.0)));
            ui.add_space(4.0);
            let mut job = LayoutJob::default();
            job.append("BENCH SUITE", 0.0, tracked(legend_font(16.0), VALUE, 2.0));
            job.append(env!("CARGO_PKG_VERSION"), 10.0, face(figure(12.0), LEGEND));
            ui.label(job);
        });
        ui.add_space(6.0);
        let crowded = ui.available_width() < 470.0;
        ui.horizontal(|ui| {
            self.page_tabs(ui);
            if crowded {
                return;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.narrow_buttons(ui, acts, checking);
            });
        });
        if crowded {
            ui.add_space(6.0);
            ui.horizontal(|ui| self.narrow_buttons(ui, acts, checking));
        }
        if !self.agent.open && !self.disks.open && !self.system.open {
            ui.add_space(6.0);
            let r = egui_bench::form::field(ui, &mut self.search, "search tools");
            let id = r.id;
            ui.ctx().data_mut(|d| d.insert_temp(search_id(), id));
            if r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.search.clear();
            }
        }
    }

    fn narrow_buttons(&mut self, ui: &mut Ui, acts: &mut Vec<Act>, checking: bool) {
        let label = if checking { "checking" } else { "update" };
        if ui.add(Key::new(label).outline(VALUE).enabled(!checking)).clicked() {
            acts.push(Act::Check);
        }
        if ui.add(Key::new("settings").outline(VALUE)).clicked() {
            acts.push(Act::Settings);
        }
    }

    fn page_tabs(&mut self, ui: &mut Ui) {
        let mut page = if self.agent.open {
            Page::Agent
        } else if self.disks.open {
            Page::Disks
        } else if self.system.open {
            Page::System
        } else {
            Page::Tools
        };
        let before = page;
        let agent = match (self.agent.needs_you(), self.agent.chat.busy()) {
            (true, _) => "agent needs you",
            (false, true) => "agent working",
            (false, false) => "agent",
        };
        let mut pages = vec![(Page::Tools, "tools", None), (Page::Agent, agent, None)];
        if self.disks.available {
            pages.push((Page::Disks, "disks", None));
        }
        pages.push((Page::System, "system", None));
        segments(ui, &mut page, &pages);
        if page != before {
            self.reader.open = None;
        }
        self.agent.open = page == Page::Agent;
        self.disks.open = page == Page::Disks;
        self.system.open = page == Page::System;
    }

    fn system_acts(&mut self, ctx: &egui::Context, acts: Vec<crate::machine::SystemAct>) {
        for act in acts {
            match act {
                crate::machine::SystemAct::Copy => ctx.copy_text(self.system.report(&self.gpu)),
                crate::machine::SystemAct::OpenDisks => {
                    self.system.open = false;
                    self.disks.open = true;
                }
            }
        }
    }

    fn suite_banner_wanted(&self) -> bool {
        matches!(self.suite.state(), State::Newer(_)) || self.suite.install_state() != Install::Idle
    }

    fn suite_banner(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        let r = ui.max_rect();
        ui.painter().rect_filled(
            Rect::from_min_max(
                r.left_top() - vec2(20.0, 8.0),
                pos2(r.left() - 17.0, r.bottom() + 8.0),
            ),
            0.0,
            READOUT,
        );
        let latest = self.suite.state().release().map(|r| r.version.clone()).unwrap_or_default();
        ui.horizontal(|ui| {
            let install = self.suite.install_state();
            let line = match &install {
                Install::Done(_) => Line::new()
                    .legend("bench suite")
                    .set(latest.clone())
                    .note("is installed. Restart to use it."),
                Install::Failed(e) => Line::new()
                    .legend("bench suite")
                    .note(format!("could not update: {e}"))
                    .tint(FAULT),
                Install::Fetching { .. } => {
                    Line::new().legend("bench suite").set(latest.clone()).note("is on its way")
                }
                Install::Unpacking => {
                    Line::new().legend("bench suite").set(latest.clone()).note("installing")
                }
                Install::Idle => Line::new()
                    .legend("bench suite")
                    .set(latest.clone())
                    .note(format!("is out. You have {}.", env!("CARGO_PKG_VERSION"))),
            };
            line.show(ui);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| match install {
                Install::Done(_) => {
                    if ui.add(Key::new("restart").solid(READOUT)).clicked() {
                        acts.push(Act::Restart);
                    }
                }
                Install::Idle | Install::Failed(_) => {
                    let ready = self.target.is_some();
                    if ui.add(Key::new("update the suite").solid(READOUT).enabled(ready)).clicked()
                    {
                        acts.push(Act::UpdateSelf);
                    }
                    ui.add_space(8.0);
                    if ui
                        .add(Key::new("what is new").outline(VALUE))
                        .on_hover_text("read the changelog before updating")
                        .clicked()
                    {
                        acts.push(Act::SuitePage(crate::docs::Tab::Changelog));
                    }
                }
                busy_state => {
                    if let Some((done, label)) = progress(&busy_state) {
                        let (rect, _) = ui.allocate_exact_size(vec2(260.0, KEY_H), Sense::hover());
                        busy(ui, rect, done, &label, READOUT);
                    }
                }
            });
        });
    }

    fn header_note(&self) -> (String, Color32) {
        if self.offline() {
            return (crate::image::OFFLINE_NOTE.to_string(), WARN);
        }
        if !self.checking()
            && let Some(e) = self.check_failure()
        {
            return (format!("could not check for updates: {e}"), FAULT);
        }
        let installing: Vec<&str> = self
            .slots
            .iter()
            .filter(|s| s.updater.install_state().busy())
            .map(|s| s.tool.title)
            .collect();
        if !installing.is_empty() {
            return (format!("installing {}", installing.join(", ")), LEGEND);
        }
        let text = match (self.checking(), self.checked) {
            (true, _) => "asking GitHub for the newest releases".to_string(),
            (false, Some(at)) => format!("checked {}", ago(at)),
            (false, None) => "not checked yet".to_string(),
        };
        (text, LEGEND)
    }

    fn toast(&mut self, ctx: &egui::Context) {
        let Some((msg, fault)) = self.status.clone() else {
            return;
        };
        let tone = if fault { Tone::Fault } else { Tone::Ok };
        if egui_bench::toast::toast(ctx, "status", &msg, tone) {
            self.status = None;
        }
    }

    fn body(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        self.filter_row(ui, acts);
        ui.add_space(20.0);
        let visible: Vec<usize> =
            (0..self.slots.len()).filter(|&i| self.matches(&self.slots[i])).collect();
        if visible.is_empty() {
            return self.empty(ui, acts);
        }
        let whole = self.filter == Filter::All && self.search.trim().is_empty();
        let width = ui.available_width();
        let bays = Group::ALL.len() as f32;
        if whole && width >= bays * CARD_MIN_W + (bays - 1.0) * BAY_GAP {
            self.bays(ui, acts);
        } else if whole {
            for group in Group::ALL {
                let members: Vec<usize> = visible
                    .iter()
                    .copied()
                    .filter(|&i| self.slots[i].tool.group == group)
                    .collect();
                heading(ui, group.label());
                ui.add_space(10.0);
                self.grid(ui, &members, acts);
                ui.add_space(14.0);
            }
        } else {
            self.grid(ui, &visible, acts);
        }
    }

    fn bays(&self, ui: &mut Ui, acts: &mut Vec<Act>) {
        let width = ui.available_width();
        let n = Group::ALL.len();
        let bay_w = (width - BAY_GAP * (n as f32 - 1.0)) / n as f32;
        let tallest = Group::ALL
            .iter()
            .map(|g| self.slots.iter().filter(|s| s.tool.group == *g).count())
            .max()
            .unwrap_or(0) as f32;
        let height = HEAD_H + tallest * (CARD_H + GAP);
        let (area, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        for (b, group) in Group::ALL.iter().enumerate() {
            let left = area.left() + b as f32 * (bay_w + BAY_GAP);
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(Rect::from_min_size(pos2(left, area.top()), vec2(bay_w, height))),
            );
            heading(&mut child, group.label());
            let mut top = area.top() + HEAD_H;
            for i in (0..self.slots.len()).filter(|&i| self.slots[i].tool.group == *group) {
                let rect = Rect::from_min_size(pos2(left, top), vec2(bay_w, CARD_H));
                if ui.is_rect_visible(rect) {
                    self.card(ui, rect, i, acts);
                }
                top += CARD_H + GAP;
            }
        }
    }

    fn filter_row(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        let pending = self.pending();
        let all = Key::new(format!("install all ({pending})")).solid(READOUT);
        let all_w = all.width(ui);
        let mut below = false;
        ui.horizontal(|ui| {
            let options = [
                (Filter::All, "all", Some(self.count(Filter::All))),
                (Filter::Installed, "installed", Some(self.count(Filter::Installed))),
                (Filter::Updates, "updates", Some(self.count(Filter::Updates))),
                (Filter::Missing, "not installed", Some(self.count(Filter::Missing))),
            ];
            segments(ui, &mut self.filter, &options);
            if pending == 0 {
                return;
            }
            if ui.available_width() < all_w + 16.0 {
                below = true;
                return;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                install_all(ui, all, acts);
            });
        });
        if below {
            ui.add_space(8.0);
            install_all(ui, Key::new(format!("install all ({pending})")).solid(READOUT), acts);
        }
    }

    fn grid(&self, ui: &mut Ui, members: &[usize], acts: &mut Vec<Act>) {
        let width = ui.available_width();
        let cols = ((width + GAP) / (CARD_MIN_W + GAP)).floor().max(1.0) as usize;
        let card_w = (width - GAP * (cols as f32 - 1.0)) / cols as f32;
        for row in members.chunks(cols) {
            let (strip, _) = ui.allocate_exact_size(vec2(width, CARD_H), Sense::hover());
            for (c, &i) in row.iter().enumerate() {
                let x = strip.left() + c as f32 * (card_w + GAP);
                let rect = Rect::from_min_size(pos2(x, strip.top()), vec2(card_w, CARD_H));
                if ui.is_rect_visible(rect) {
                    self.card(ui, rect, i, acts);
                }
            }
            ui.add_space(GAP);
        }
    }

    fn card(&self, ui: &mut Ui, rect: Rect, i: usize, acts: &mut Vec<Act>) {
        let slot = &self.slots[i];
        let tool = slot.tool;
        let state = slot.updater.state();
        let install = slot.updater.install_state();
        let current = slot.updater.current();
        let release = state.release().cloned();
        let behind = slot.behind();
        let running = slot.running.len();
        let installable = slot.installable(self.target);

        let hovered = ui.rect_contains_pointer(rect);
        let open_page = ui.interact(rect, Id::unique(("card", i)), Sense::click());
        if hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if open_page.clicked() {
            acts.push(Act::Page(i, crate::docs::Tab::Overview));
        }
        let p = ui.painter().clone();
        p.rect_filled(rect, R, PANEL);
        p.rect_stroke(
            rect,
            R,
            Stroke::new(1.0, if hovered { BAND } else { ETCH }),
            StrokeKind::Inside,
        );
        if running > 0 || behind {
            let rail = if running > 0 { OK } else { READOUT };
            p.rect_filled(
                Rect::from_min_size(rect.left_top(), vec2(3.0, rect.height())),
                CornerRadius { nw: 2, sw: 2, ne: 0, se: 0 },
                rail,
            );
        }

        let icon_rect = Rect::from_min_size(rect.left_top() + vec2(PAD, PAD), Vec2::splat(ICON));
        egui::Image::new(icon(tool)).paint_at(ui, icon_rect);
        if running > 0 {
            let c = icon_rect.right_bottom() - vec2(2.0, 2.0);
            p.circle_filled(c, 6.0, PANEL);
            p.circle_filled(c, 4.0, OK);
        }

        let text_x = icon_rect.right() + 14.0;
        let mut name_right = rect.right() - PAD;
        if running > 0 {
            let text = if running > 1 { format!("running {running}") } else { "running".into() };
            let corner = Rect::from_min_max(
                pos2(text_x, rect.top() + PAD),
                pos2(rect.right() - PAD, rect.top() + PAD + 22.0),
            );
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(corner)
                    .layout(egui::Layout::right_to_left(egui::Align::Min)),
            );
            name_right = chip(&mut child, &text, OK, true).rect.left() - 8.0;
        }
        let name = elide(ui, tool.title, face(legend_font(20.0), VALUE), name_right - text_x);
        p.galley(pos2(text_x, icon_rect.top() + 1.0), name, VALUE);
        let tag_w = rect.right() - PAD - text_x;
        let tagline = elide(ui, tool.tagline, face(FontId::proportional(13.0), LEGEND), tag_w);
        p.galley(pos2(text_x, icon_rect.top() + 28.0), tagline, LEGEND);

        let inner_w = rect.width() - 2.0 * PAD;
        let row1 = pos2(rect.left() + PAD, icon_rect.bottom() + 16.0);
        let version = version_line(slot, current.as_deref(), &state, release.as_ref());
        let version = elide_job(ui, version, inner_w);
        p.galley(row1, version, VALUE);

        let row2 = Rect::from_min_size(row1 + vec2(0.0, 22.0), vec2(inner_w, 16.0));
        self.detail(ui, row2, slot, &install, &state, installable.as_ref().map(|(_, a)| a.bytes));

        let keys_top = rect.bottom() - PAD - KEY_H;
        let menu_rect =
            Rect::from_min_size(pos2(rect.right() - PAD - KEY_H, keys_top), Vec2::splat(KEY_H));
        let row_rect = Rect::from_min_max(
            pos2(rect.left() + PAD, keys_top),
            pos2(menu_rect.left() - 8.0, keys_top + KEY_H),
        );
        if let Some((done, label)) = progress(&install) {
            busy(ui, row_rect, done, &label, READOUT);
        } else {
            self.keys(
                ui,
                row_rect,
                i,
                &state,
                release.as_ref(),
                current.as_deref(),
                installable.is_some(),
                acts,
            );
        }
        let menu = Key::more().id_salt(("menu", i)).paint(ui, menu_rect).on_hover_text("more");
        self.card_menu(&menu, i, release.as_ref().map(|r| r.page.clone()), acts);
    }

    #[allow(clippy::too_many_arguments)]
    fn keys(
        &self,
        ui: &mut Ui,
        row: Rect,
        i: usize,
        state: &State,
        release: Option<&egui_bench::update::Release>,
        current: Option<&str>,
        installable: bool,
        acts: &mut Vec<Act>,
    ) {
        let slot = &self.slots[i];
        let failed = matches!(slot.updater.install_state(), Install::Failed(_));
        let secondary = match (&slot.exe, release) {
            (Some(_), Some(r)) if matches!(state, State::Newer(_)) && installable => {
                let label = if failed {
                    "retry"
                } else if slot.managed && current.is_some() {
                    "update"
                } else {
                    "install"
                };
                let hover = if slot.managed {
                    format!("download and install {}", r.version)
                } else {
                    format!(
                        "install {} the usual way, used from then on instead of the copy it found",
                        r.version
                    )
                };
                Some((label, hover))
            }
            _ => None,
        };
        let second_w = secondary.as_ref().map(|(l, _)| Key::new(*l).width(ui) + 8.0).unwrap_or(0.0);
        let primary_rect =
            Rect::from_min_max(row.left_top(), pos2(row.right() - second_w, row.bottom()));
        match &slot.exe {
            Some(_) if slot.tool.takes_folders() => {
                let resp = Key::new("open project")
                    .solid(VALUE)
                    .id_salt(("launch", i))
                    .paint(ui, primary_rect)
                    .on_hover_text(format!("pick a project folder to open in {}", slot.tool.title));
                if resp.clicked() {
                    acts.push(Act::Pick(i));
                }
            }
            Some(exe) => {
                let resp = Key::new("launch")
                    .solid(VALUE)
                    .id_salt(("launch", i))
                    .paint(ui, primary_rect)
                    .on_hover_text(format!("start {}", exe.display()));
                if resp.clicked() {
                    acts.push(Act::Launch(i, None));
                }
            }
            None => {
                if Key::new(if failed { "retry" } else { "install" })
                    .solid(READOUT)
                    .enabled(installable)
                    .id_salt(("install", i))
                    .paint(ui, primary_rect)
                    .clicked()
                {
                    acts.push(Act::Install(i));
                }
            }
        }
        if let Some((label, hover)) = secondary {
            let r = Rect::from_min_max(
                pos2(row.right() - second_w + 8.0, row.top()),
                row.right_bottom(),
            );
            if Key::new(label)
                .outline(READOUT)
                .id_salt(("second", i))
                .paint(ui, r)
                .on_hover_text(hover)
                .clicked()
            {
                acts.push(Act::Install(i));
            }
        }
    }

    fn detail(
        &self,
        ui: &mut Ui,
        row: Rect,
        slot: &Slot,
        install: &Install,
        state: &State,
        bytes: Option<u64>,
    ) {
        let p = ui.painter().clone();
        let note = |text: String, tint: Color32| {
            let g = elide(ui, &text, face(FontId::proportional(12.5), tint), row.width());
            p.galley(row.left_top(), g, tint);
        };
        match install {
            Install::Fetching { .. } | Install::Unpacking => {
                let to = state.release().map(|r| r.version.clone()).unwrap_or_default();
                let what = match (&slot.exe, slot.managed) {
                    (Some(_), true) => format!("updating to {to}"),
                    _ => format!("installing {to}"),
                };
                return note(what, LEGEND);
            }
            Install::Failed(e) => {
                note(e.clone(), FAULT);
                ui.interact(row, Id::unique(("failed", slot.tool.name)), Sense::hover())
                    .on_hover_text(e);
                return;
            }
            Install::Done(msg) if slot.exe.is_none() => return note(msg.clone(), OK),
            _ => {}
        }
        if let (State::Failed(e), None) = (state, &slot.exe) {
            note("waiting on GitHub for the latest release".into(), LEGEND);
            ui.interact(row, Id::unique(("why", slot.tool.name)), Sense::hover()).on_hover_text(e);
            return;
        }
        if slot.managed && !slot.behind() && slot.tool.skill.is_some() {
            match &slot.skills {
                Err(e) => return note(e.clone(), FAULT),
                Ok(placed) if !placed.is_empty() => {
                    note(skill_line(slot.tool, placed), LEGEND);
                    ui.interact(row, Id::unique(("skill", slot.tool.name)), Sense::hover())
                        .on_hover_text(skill_hover(placed));
                    return;
                }
                Ok(_) => {}
            }
        }
        let target = self.target.map(Target::label).unwrap_or("this machine");
        match (&slot.exe, state.release(), bytes) {
            (Some(exe), release, bytes) => {
                let released = release.and_then(|r| date(&r.published));
                let text = match (slot.managed, slot.behind(), release, released, bytes) {
                    (true, true, Some(r), Some(d), Some(b)) => {
                        format!("{} came out {d}, a {} download", r.version, megabytes(b))
                    }
                    (true, false, _, Some(d), _) => format!("released {d}"),
                    (true, _, _, _, _) => "kept up to date by the suite".to_string(),
                    (false, _, _, _, _) => format!("found at {}", tidy(exe)),
                };
                note(text, LEGEND);
                ui.interact(row, Id::unique(("where", slot.tool.name)), Sense::hover())
                    .on_hover_text(exe.display().to_string());
            }
            (None, Some(r), Some(b)) => {
                let when =
                    date(&r.published).map(|d| format!("released {d}, ")).unwrap_or_default();
                note(format!("{when}{} download", megabytes(b)), LEGEND)
            }
            (None, Some(r), None) => note(format!("{} has no build for {target}", r.tag), LEGEND),
            (None, None, _) => note("looking for the latest release".into(), LEGEND),
        }
    }

    fn card_menu(&self, button: &Response, i: usize, page: Option<String>, acts: &mut Vec<Act>) {
        let slot = &self.slots[i];
        let tool = slot.tool;
        egui::Popup::menu(button).width(240.0).show(|ui| {
            ui.spacing_mut().button_padding = vec2(10.0, 6.0);
            if slot.exe.is_some() && !tool.suffixes().is_empty() {
                let label =
                    if tool.takes_folders() { "Open a project…" } else { "Open a file…" };
                if ui.add(Key::new(label).outline(VALUE).min_width(ui.available_width())).clicked()
                {
                    acts.push(Act::Pick(i));
                }
                if !slot.recent.is_empty() {
                    ui.add_space(4.0);
                    ui.label(legend("recent"));
                    for path in &slot.recent {
                        let there = path.exists();
                        let text = file_label(path);
                        if ui
                            .add(
                                Key::new(text)
                                    .outline(if there { VALUE } else { LEGEND })
                                    .enabled(there)
                                    .min_width(ui.available_width()),
                            )
                            .on_hover_text(tidy(path))
                            .clicked()
                        {
                            acts.push(Act::Launch(i, Some(path.clone())));
                        }
                    }
                    if ui
                        .add(
                            Key::new("Forget recent files")
                                .outline(VALUE)
                                .min_width(ui.available_width()),
                        )
                        .clicked()
                    {
                        acts.push(Act::Forget(i));
                    }
                }
            }
            if ui
                .add(Key::new("Open its page").outline(VALUE).min_width(ui.available_width()))
                .clicked()
            {
                acts.push(Act::Page(i, crate::docs::Tab::Overview));
            }
            if ui
                .add(Key::new("Read the README").outline(VALUE).min_width(ui.available_width()))
                .clicked()
            {
                acts.push(Act::Page(i, crate::docs::Tab::Readme));
            }
            if ui
                .add(Key::new("Read the changelog").outline(VALUE).min_width(ui.available_width()))
                .clicked()
            {
                acts.push(Act::Page(i, crate::docs::Tab::Changelog));
            }
            if let Some(page) = page.filter(|p| !p.is_empty())
                && ui
                    .add(
                        Key::new("Release page on GitHub")
                            .outline(VALUE)
                            .min_width(ui.available_width()),
                    )
                    .clicked()
            {
                acts.push(Act::Url(page));
            }
            if ui
                .add(Key::new("Source on GitHub").outline(VALUE).min_width(ui.available_width()))
                .clicked()
            {
                acts.push(Act::Url(format!("https://github.com/{}", tool.repo)));
            }
            if slot.exe.is_some()
                && ui
                    .add(Key::new("Show in folder").outline(VALUE).min_width(ui.available_width()))
                    .clicked()
            {
                acts.push(Act::Reveal(i));
            }
            if let Ok(placed) = &slot.skills
                && let Some(shared) = placed.iter().find(|p| p.agent.is_none())
                && ui
                    .add(
                        Key::new("Show agent skill").outline(VALUE).min_width(ui.available_width()),
                    )
                    .on_hover_text(tidy(&shared.path))
                    .clicked()
            {
                acts.push(Act::RevealPath(shared.path.clone()));
            }
            if slot.managed
                && ui
                    .add(Key::new("Uninstall").outline(FAULT).min_width(ui.available_width()))
                    .on_hover_text("remove it from this machine")
                    .clicked()
            {
                acts.push(Act::Uninstall(i));
            }
        });
    }

    fn empty(&self, ui: &mut Ui, acts: &mut Vec<Act>) {
        let (title, body) = if !self.search.trim().is_empty() {
            (
                format!("No tool matches \"{}\"", self.search.trim()),
                "Try a word from what it does, like CAD or radio.".to_string(),
            )
        } else {
            match self.filter {
                Filter::Updates => (
                    "Everything is up to date".into(),
                    "Installed tools are on their latest release.".into(),
                ),
                Filter::Installed => (
                    "Nothing is installed yet".into(),
                    "Install a tool from the full list, or all of them at once.".into(),
                ),
                Filter::Missing => {
                    ("Every tool is installed".into(), "Launch them from the full list.".into())
                }
                Filter::All => ("No tools".into(), String::new()),
            }
        };
        ui.add_space(40.0);
        ui.vertical_centered(|ui| {
            ui.label(egui::RichText::new(title).font(legend_font(20.0)).color(VALUE));
            ui.add_space(6.0);
            note(ui, body, LEGEND);
            ui.add_space(14.0);
            if self.filter == Filter::Installed
                && self.pending() > 0
                && self.search.trim().is_empty()
            {
                if ui.add(Key::new("install all").solid(READOUT).min_width(160.0)).clicked() {
                    acts.push(Act::InstallAll);
                }
            } else if (self.filter != Filter::All || !self.search.trim().is_empty())
                && ui.add(Key::new("show all tools").outline(VALUE).min_width(160.0)).clicked()
            {
                acts.push(Act::ShowAll);
            }
        });
    }

    fn confirm_removal(&mut self, ctx: &egui::Context, acts: &mut Vec<Act>) {
        let Some(i) = self.removing else { return };
        let tool = self.slots[i].tool;
        let modal = egui::Modal::new(Id::unique("remove"))
            .backdrop_color(egui::Color32::from_black_alpha(150))
            .show(ctx, |ui| {
                ui.set_width(380.0);
                modal_title(ui, &format!("Uninstall {}?", tool.title));
                note(ui, install::removal(tool), LEGEND);
                if source::used(&install::home(tool)) > 0 {
                    ui.add_space(8.0);
                    ui.checkbox(
                        &mut self.keep_on_remove,
                        format!(
                            "keep its source code ({})",
                            megabytes(source::used(&install::home(tool)))
                        ),
                    );
                }
                footer(ui, |ui| {
                    if ui.add(Key::new("uninstall").solid(FAULT).min_width(120.0)).clicked() {
                        acts.push(Act::Remove(i, self.keep_on_remove));
                        self.removing = None;
                    }
                    if ui.add(Key::new("keep it").outline(VALUE).min_width(120.0)).clicked() {
                        self.removing = None;
                    }
                });
            });
        if modal.should_close() {
            self.removing = None;
        }
    }

    fn settings(&mut self, ctx: &egui::Context, acts: &mut Vec<Act>) {
        if !self.settings_open {
            return;
        }
        let mut close = false;
        let width = 420.0_f32.min(ctx.content_rect().width() - 48.0);
        let modal = egui::Modal::new(Id::unique("settings"))
            .backdrop_color(egui::Color32::from_black_alpha(150))
            .show(ctx, |ui| {
                ui.set_width(width);
                modal_title(ui, "Settings");
                ui.checkbox(&mut self.keep_source, "keep source with every install");
                note(
                    ui,
                    "Downloads each tool's source code beside it, so you can read, change and \
                     rebuild it without GitHub.",
                    LEGEND,
                );
                ui.add_space(8.0);
                let mut level = crate::log::level().unwrap_or(log::Level::Info);
                let levels = [
                    (log::Level::Error, "error", None),
                    (log::Level::Warn, "warn", None),
                    (log::Level::Info, "info", None),
                    (log::Level::Debug, "debug", None),
                    (log::Level::Trace, "trace", None),
                ];
                segments(ui, &mut level, &levels);
                if crate::log::level() != Some(level)
                    && let Err(e) = crate::config::set("log.level", crate::log::level_text(level))
                {
                    log::warn!("the log level could not be saved: {e}");
                }
                note(
                    ui,
                    "Every step of an install, update or removal is written to the log. The \
                     level decides how much detail.",
                    LEGEND,
                );
                ui.add_space(8.0);
                let default = crate::log::keep_default();
                let mut keep = self.keep_logs.unwrap_or(default);
                let narrow = ui.available_width() < 340.0;
                ui.horizontal_wrapped(|ui| {
                    if !narrow {
                        ui.label(legend("log files kept"));
                    }
                    let response = ui.add(
                        egui::Slider::new(&mut keep, crate::log::KEEP_MIN..=default + 5)
                            .max_decimals(0)
                            .text(if narrow { "kept" } else { "log files kept" }),
                    );
                    if response.changed() && let Err(e) = crate::config::set("log.keep", &keep.to_string()) {
                        log::warn!("the kept log count could not be saved: {e}");
                    }
                    ui.label(legend(format!("of runs, default {default}")));
                });
                note(
                    ui,
                    "How many log files are kept. Each holds about one run of installs at the \
                     level above, measured on this machine.",
                    LEGEND,
                );
                ui.add_space(8.0);
                let log_path = crate::log::path();
                let opened = ui
                    .add(Key::new("open the log folder").outline(VALUE).min_width(ui.available_width()))
                    .on_hover_text(log_path.display().to_string());
                if opened.clicked() {
                    acts.push(Act::RevealPath(log_path));
                }
                ui.add_space(8.0);
                reading(ui, "source on disk", megabytes(source::total_used()));
                reading(
                    ui,
                    "renderer",
                    self.gpu.trim_start_matches("bench-suite: gpu ").to_string(),
                );
                if let Some(sb) = self.secure_boot {
                    reading(ui, "Secure Boot", sb.summary());
                    if let Some(steps) = sb.steps() {
                        ui.add_space(4.0);
                        note(ui, steps, LEGEND);
                    }
                }
                footer(ui, |ui| {
                    if ui.add(Key::new("done").outline(VALUE).min_width(120.0)).clicked() {
                        close = true;
                    }
                });
            });
        if close || modal.should_close() {
            self.settings_open = false;
        }
    }

    fn drop_overlay(&self, ctx: &egui::Context) {
        let Some(hovered) = egui_bench::drop::hovering(ctx) else { return };
        let first = hovered.into_iter().next().flatten();
        let target = first.as_ref().and_then(|path| self.slot_for(path));
        let tint = if first.is_some() && target.is_none() { FAULT } else { READOUT };
        let (headline, note) = match (&first, target) {
            (Some(path), Some(i)) => {
                let slot = &self.slots[i];
                let note = if slot.exe.is_some() {
                    format!("{} will open it", slot.tool.title)
                } else {
                    format!("{} is not installed yet", slot.tool.title)
                };
                (format!("Open {}", file_label(path)), note)
            }
            (Some(path), None) => (
                format!("Nothing here opens {}", file_label(path)),
                "The tools read part files, board files, project folders, thermal images and G-code"
                    .to_string(),
            ),
            (None, _) => ("Drop to open".into(), "It goes to the tool that reads it".into()),
        };
        let glyph = target.map(|i| self.slots[i].tool).unwrap_or(&SUITE);
        egui_bench::drop::overlay(ctx, Some(icon(glyph)), &headline, &note, tint);
    }
}

fn version_line(
    slot: &Slot,
    current: Option<&str>,
    state: &State,
    release: Option<&egui_bench::update::Release>,
) -> LayoutJob {
    let installed = slot.exe.is_some();
    let line = match (installed, current) {
        (false, _) => Line::new(),
        (true, Some(v)) => Line::new().legend("installed").value(v.to_string()),
        (true, None) => Line::new().legend("installed").note("unknown version"),
    };
    let next = |line: Line| if installed { line.gap(16.0) } else { line };
    let line = match (state, release) {
        (State::Checking, _) => next(line).legend("latest").note("checking"),
        (State::Current(_), _) if current.is_some() => line.note("up to date"),
        (State::Newer(r), _) if installed && current.is_some() => {
            next(line).legend("latest").set(r.version.clone())
        }
        (_, Some(r)) if installed => next(line).legend("latest").value(r.version.clone()),
        (_, Some(r)) => line.legend("latest").value(r.version.clone()),
        _ if installed => line,
        _ => line.legend("latest").note("unknown"),
    };
    line.job()
}

fn install_all(ui: &mut Ui, key: Key, acts: &mut Vec<Act>) {
    let r = ui.add(key).on_hover_text("install every missing tool and update the ones behind");
    if r.clicked() {
        acts.push(Act::InstallAll);
    }
}

fn progress(install: &Install) -> Option<(Option<f32>, String)> {
    match install {
        Install::Fetching { got, total } if *total > 0 => Some((
            Some(*got as f32 / *total as f32),
            format!("downloading {}", fraction(*got, *total)),
        )),
        Install::Fetching { got, .. } => Some((None, format!("downloading {}", megabytes(*got)))),
        Install::Unpacking => Some((None, "installing".into())),
        _ => None,
    }
}

pub(crate) fn rule(ui: &Ui, a: Pos2, b: Pos2) {
    ui.painter().line_segment([a, b], Stroke::new(1.0, ETCH));
}

pub(crate) fn face(font: FontId, color: Color32) -> TextFormat {
    TextFormat { font_id: font, color, ..Default::default() }
}

fn tracked(font: FontId, color: Color32, spacing: f32) -> TextFormat {
    TextFormat { font_id: font, color, extra_letter_spacing: spacing, ..Default::default() }
}

fn elide(ui: &Ui, text: &str, format: TextFormat, width: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = LayoutJob::default();
    job.append(text, 0.0, format);
    elide_job(ui, job, width)
}

fn elide_job(ui: &Ui, mut job: LayoutJob, width: f32) -> std::sync::Arc<egui::Galley> {
    job.wrap.max_width = width.max(10.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    ui.fonts_mut(|f| f.layout_job(job))
}

fn search_id() -> Id {
    Id::unique("search")
}

pub(crate) fn megabytes(bytes: u64) -> String {
    format!("{:.0} MB", (bytes as f64 / 1_000_000.0).max(1.0))
}

fn fraction(got: u64, total: u64) -> String {
    if total > 0 {
        format!("{:.0} of {}", got as f64 / 1_000_000.0, megabytes(total))
    } else {
        megabytes(got)
    }
}

fn ago(at: Instant) -> String {
    let s = at.elapsed().as_secs();
    match s {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", s / 60),
        _ => format!("{} h ago", s / 3600),
    }
}

pub(crate) fn date(iso: &str) -> Option<String> {
    let mut parts = iso.get(..10)?.split('-');
    let (y, m, d) = (parts.next()?, parts.next()?, parts.next()?);
    let month =
        ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
            .get(m.parse::<usize>().ok()?.checked_sub(1)?)?;
    Some(format!("{} {month} {y}", d.parse::<u32>().ok()?))
}

pub(crate) fn skill_line(tool: &Tool, placed: &[Placed]) -> String {
    let linked: Vec<&str> =
        placed.iter().filter(|p| p.how != How::Theirs).filter_map(|p| p.agent).collect();
    match placed.iter().find(|p| p.agent.is_none()) {
        Some(p) if p.how == How::Theirs => {
            format!("your own {} skill in {} is kept", tool.name, tidy(&p.path))
        }
        Some(_) if linked.is_empty() => "agent skill installed for your agents".to_string(),
        Some(_) => format!("agent skill installed, linked for {}", linked.join(", ")),
        None => format!("agent skill linked for {}", linked.join(", ")),
    }
}

pub(crate) fn skill_hover(placed: &[Placed]) -> String {
    let mut lines: Vec<String> = placed
        .iter()
        .map(|p| {
            let how = match p.how {
                How::Copied => "installed",
                How::Linked => "linked",
                How::Theirs => "left as it was",
            };
            format!("{} {how}", tidy(&p.path))
        })
        .collect();
    lines.push(format!("read by {} and others", skills::readers(placed)));
    lines.join("\n")
}

pub(crate) fn tidy(path: &Path) -> String {
    match std::env::home_dir().and_then(|h| path.strip_prefix(h).ok().map(Path::to_path_buf)) {
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_bench::update::{Asset, Updater, parse};
    use egui_kittest::Harness;

    fn hub() -> Hub {
        let ctx = egui::Context::default();
        Hub {
            slots: crate::catalog::TOOLS
                .iter()
                .map(|tool| Slot {
                    tool,
                    exe: None,
                    managed: false,
                    updater: Updater::new(tool.repo, None),
                    settled: true,
                    running: Vec::new(),
                    recent: Vec::new(),
                    skills: Ok(Vec::new()),
                })
                .collect(),
            suite: Updater::new(SUITE.repo, Some("0.0.1".into())),
            target: Some(Target::LinuxX64),
            picking: None,
            status: None,
            filter: Filter::All,
            search: "battery".into(),
            checked: None,
            removing: None,
            keep_on_remove: true,
            keep_source: false,
            keep_logs: None,
            settings_open: false,
            gpu: String::new(),
            secure_boot: None,
            network: crate::image::Network::default(),
            online_since: None,
            work: std::sync::mpsc::channel(),
            agent: crate::agent::new(&ctx, false),
            reader: crate::docs::Reader::default(),
            disks: crate::disks::Disks::default(),
            system: crate::machine::System::default(),
        }
    }

    fn counting_server() -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let hits = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let seen = hits.clone();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut buf = [0u8; 2048];
                let _ = stream.read(&mut buf);
                seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let _ = stream.write_all(
                    b"HTTP/1.1 503 Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
            }
        });
        (format!("http://{addr}/tool"), hits)
    }

    fn settle(up: &Updater) {
        let started = Instant::now();
        while up.install_state().busy() && started.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn fail_the_install(hub: &Hub, url: &str) {
        let slot = &hub.slots[hub_index(hub)];
        let asset = Asset { name: "tool.tar.gz".into(), url: url.into(), bytes: 10, digest: None };
        let release = parse(r#"{"tag_name":"v9.9.9"}"#).unwrap();
        slot.updater.install(&egui::Context::default(), &release, &asset, |_| Ok(()));
        settle(&slot.updater);
        assert!(matches!(slot.updater.install_state(), Install::Failed(_)));
    }

    fn hub_index(hub: &Hub) -> usize {
        hub.slots.iter().position(|s| s.tool.name == "battery-control").unwrap()
    }

    fn painted(h: &Harness<'_, Hub>) -> String {
        fn walk(s: &egui::Shape, out: &mut String) {
            match s {
                egui::Shape::Text(t) => {
                    out.push_str(t.galley.text());
                    out.push('\n');
                }
                egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                _ => {}
            }
        }
        let mut out = String::new();
        for c in &h.output().shapes {
            walk(&c.shape, &mut out);
        }
        out.to_lowercase()
    }

    fn header_labels(h: &Harness<'_, Hub>) -> Vec<(String, Rect, usize)> {
        fn walk(s: &egui::Shape, out: &mut Vec<(String, Rect, usize)>) {
            match s {
                egui::Shape::Text(t) => {
                    let rect = t.galley.rect.translate(t.pos.to_vec2());
                    out.push((t.galley.text().to_lowercase(), rect, t.galley.rows.len()));
                }
                egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                _ => {}
            }
        }
        let mut all = Vec::new();
        for c in &h.output().shapes {
            walk(&c.shape, &mut all);
        }
        let names = ["tools", "agent", "settings", "update", "check for updates"];
        all.into_iter()
            .filter(|(t, r, _)| {
                r.top() < 120.0 && (t.starts_with("bench suite") || names.contains(&t.as_str()))
            })
            .collect()
    }

    fn assert_header_fits(h: &Harness<'_, Hub>, size: [f32; 2]) {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(size[0], size[1]));
        let labels = header_labels(h);
        assert!(labels.len() >= 5, "{size:?}: header labels {labels:?}");
        for (i, (text, rect, rows)) in labels.iter().enumerate() {
            assert_eq!(*rows, 1, "{size:?}: {text:?} wraps onto {rows} rows");
            assert!(screen.contains_rect(*rect), "{size:?}: {text:?} leaves the screen {rect:?}");
            for (other, other_rect, _) in &labels[i + 1..] {
                assert!(
                    !rect.intersects(*other_rect),
                    "{size:?}: {text:?} {rect:?} overlaps {other:?} {other_rect:?}"
                );
            }
        }
    }

    fn render(hub: Hub, size: [f32; 2]) -> Harness<'static, Hub> {
        let mut setup = egui_kittest::wgpu::default_wgpu_setup();
        if let egui_wgpu::WgpuSetup::CreateNew(new) = &mut setup {
            new.instance_descriptor.flags = egui_wgpu::wgpu::InstanceFlags::empty();
        }
        let mut h = {
            let _vulkan = crate::test_support::GPU_INSTANCE.lock().unwrap_or_else(|e| e.into_inner());
            Harness::builder().with_size(size).wgpu_setup(setup).build_ui_state(
                |ui, hub: &mut Hub| {
                    egui_bench::theme::install(ui.ctx());
                    egui_extras::install_image_loaders(ui.ctx());
                    eframe::App::ui(hub, ui, &mut eframe::Frame::_new_kittest());
                },
                hub,
            )
        };
        h.run_steps(4);
        h
    }

    #[test]
    fn offline_on_the_stick_says_where_the_network_icon_is() {
        let mut hub = hub();
        hub.search.clear();
        hub.network = crate::image::Network::fixed(crate::image::Connectivity::None);
        let (note, tint) = hub.header_note();
        assert_eq!(note, "offline: click the network icon in the taskbar");
        assert_eq!(tint, WARN);
        let h = render(hub, [1280.0, 800.0]);
        let text = painted(&h);
        assert!(text.contains("offline: click the network icon in the taskbar"), "{text}");
        assert!(!text.contains("could not check"), "{text}");
        assert!(text.contains("search tools"), "{text}");
        assert_header_fits(&h, [1280.0, 800.0]);

        let mut online = self::hub();
        online.network = crate::image::Network::fixed(crate::image::Connectivity::Full);
        assert_eq!(online.header_note().0, "not checked yet");
        assert_eq!(self::hub().header_note().0, "not checked yet");
    }

    #[test]
    fn the_settings_window_offers_the_log_level_at_both_widths() {
        for size in [[1280.0, 800.0], [390.0, 844.0]] {
            let mut shown = hub();
            shown.settings_open = true;
            let mut h = render(shown, size);
            let text = painted(&h);
            for want in ["settings", "error", "warn", "info", "debug", "trace", "open the log folder"] {
                assert!(text.contains(want), "{size:?}: {want} missing from {text}");
            }
            let image = h.render().unwrap();
            let dir = std::env::var("BENCH_SHOTS")
                .unwrap_or_else(|_| std::env::temp_dir().display().to_string());
            image.save(format!("{dir}/settings-{}x{}.png", size[0], size[1])).unwrap();
        }
    }

    #[test]
    fn a_failed_install_reads_retry_and_shows_the_error() {
        let (url, _) = counting_server();
        let idle = render(hub(), [1280.0, 800.0]);
        let text = painted(&idle);
        assert!(text.contains("install") && !text.contains("retry"), "{text}");

        for size in [[1280.0, 800.0], [390.0, 844.0], [412.0, 900.0]] {
            let failing = hub();
            fail_the_install(&failing, &url);
            let mut failed = render(failing, size);
            let text = painted(&failed);
            assert!(text.contains("retry"), "{size:?}: {text}");
            assert!(text.contains("503"), "{size:?}: {text}");
            assert_header_fits(&failed, size);
            let labels = header_labels(&failed);
            let has = |name: &str| labels.iter().any(|(t, _, _)| t.starts_with(name));
            if size[0] > 1000.0 {
                assert!(has("check for updates"), "{size:?}: {labels:?}");
            } else {
                assert!(has("update") && !has("check for updates"), "{size:?}: {labels:?}");
            }
            let image = failed.render().unwrap();
            let dir = std::env::temp_dir().display().to_string();
            image.save(format!("{dir}/retry-{}x{}.png", size[0], size[1])).unwrap();
        }
    }

    #[cfg(feature = "updater-api-test")]
    mod updater_api_test {
        use super::*;
        use egui_kittest::kittest::{NodeT, Queryable};

        fn release_server() -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
            use std::io::{Read, Write};
            use std::sync::atomic::Ordering;
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap();
            let assets = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let seen = assets.clone();
            std::thread::spawn(move || {
                for mut stream in listener.incoming().flatten() {
                    let mut buf = [0u8; 2048];
                    let n = stream.read(&mut buf).unwrap_or(0);
                    let head = String::from_utf8_lossy(&buf[..n]).to_string();
                    if head.starts_with("GET /repos/v0l/battery-control/releases/latest ") {
                        let body = format!(
                            r#"{{"tag_name":"v9.9.9","assets":[{{"name":"battery-control-x86_64-unknown-linux-gnu.tar.gz","browser_download_url":"http://{addr}/asset","size":10}}]}}"#
                        );
                        let _ = write!(
                            stream,
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                    } else {
                        seen.fetch_add(1, Ordering::SeqCst);
                        let _ = stream.write_all(
                        b"HTTP/1.1 503 Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                    }
                }
            });
            (format!("http://{addr}"), assets)
        }

        #[test]
        fn clicking_retry_starts_one_more_install() {
            use std::sync::atomic::Ordering;
            let (api, assets) = release_server();
            let mut hub = hub();
            let i = hub_index(&hub);
            hub.slots[i].exe = None;
            hub.slots[i].updater = Updater::with_api(api, hub.slots[i].tool.repo, None);
            let ctx = egui::Context::default();
            hub.slots[i].updater.check(&ctx);
            let started = Instant::now();
            while hub.slots[i].updater.busy() && started.elapsed() < Duration::from_secs(10) {
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(matches!(hub.slots[i].updater.state(), State::Newer(_)));

            let mut h = render(hub, [1280.0, 800.0]);
            let press = |h: &mut Harness<'_, Hub>, label: &str| {
                h.get_all_by_label(label)
                    .find(|n| !n.accesskit_node().is_disabled())
                    .unwrap()
                    .click();
            };
            press(&mut h, "install");
            h.run_steps(2);
            settle(&h.state().slots[i].updater);
            h.run_steps(4);
            assert_eq!(assets.load(Ordering::SeqCst), 1);
            let text = painted(&h);
            assert!(text.contains("retry") && text.contains("http status: 503"), "{text}");

            press(&mut h, "retry");
            h.run_steps(2);
            settle(&h.state().slots[i].updater);
            assert_eq!(assets.load(Ordering::SeqCst), 2);
        }
    }

    #[test]
    fn a_release_date_reads_as_a_day() {
        assert_eq!(date("2026-10-02T09:00:00Z").as_deref(), Some("2 Oct 2026"));
        assert_eq!(date("nonsense"), None);
    }

    fn disk_rows() -> Vec<bench_disks::Row> {
        let row = |uuid: &str, label: &str, fstype: &str| bench_disks::Row {
            uuid: uuid.into(),
            label: label.into(),
            model: "QEMU HARDDISK".into(),
            size: 268_435_456,
            fstype: fstype.into(),
            device: "/dev/vdb".into(),
            supported: true,
            present: true,
            ..Default::default()
        };
        vec![
            bench_disks::Row {
                known: true,
                auto: true,
                path: Some("/media/bench/photos_1a2b3c4d".into()),
                mountpoint: Some("/media/bench/photos_1a2b3c4d".into()),
                mounted_ro: true,
                dirty: true,
                ..row("1a2b3c4d-5e6f-7a8b-9c0d-112233445566", "PHOTOS", "ext4")
            },
            bench_disks::Row {
                known: true,
                writable: true,
                tools: true,
                path: Some("/media/bench/card_abcd1234".into()),
                mountpoint: Some("/media/bench/card_abcd1234".into()),
                ..row("ABCD-1234", "CARD", "exfat")
            },
            row("0123456789ABCDEF", "Windows", "ntfs"),
            bench_disks::Row {
                supported: false,
                note: Some("LVM, not supported yet".into()),
                ..row("lvm-uuid-0001", "", "LVM2_member")
            },
            bench_disks::Row {
                present: false,
                known: true,
                model: String::new(),
                size: 0,
                path: Some("/media/bench/backup_77aa88bb".into()),
                ..row("77aa88bb-0000", "BACKUP", "xfs")
            },
        ]
    }

    #[test]
    fn the_disks_page_fits_phone_and_desktop() {
        for size in [[1280.0, 800.0], [390.0, 844.0], [412.0, 900.0]] {
            let mut shown = hub();
            shown.search.clear();
            shown.disks.available = true;
            shown.disks.open = true;
            shown.disks.rows = disk_rows();
            let mut h = render(shown, size);
            let image = h.render().unwrap();
            let dir = std::env::var("BENCH_SHOTS")
                .unwrap_or_else(|_| std::env::temp_dir().display().to_string());
            image.save(format!("{dir}/disks-{}x{}.png", size[0], size[1])).unwrap();
            assert_header_fits(&h, size);
            let size = [size[0], 3000.0];
            let mut tall = hub();
            tall.search.clear();
            tall.disks.available = true;
            tall.disks.open = true;
            tall.disks.rows = disk_rows();
            let h = render(tall, size);
            let text = painted(&h);
            for want in [
                "mounted read-only at /media/bench/photos_1a2b3c4d because the disk was not shut down cleanly",
                "mounted at /media/bench/card_abcd1234, writes allowed",
                "tool data is kept on this disk",
                "lvm, not supported yet",
                "not in this machine",
                "allow writes",
                "forget",
                "open",
                "unmount",
                "disks",
            ] {
                assert!(text.contains(want), "{size:?}: no {want:?} in {text}");
            }
            let screen = Rect::from_min_size(Pos2::ZERO, size.into());
            for (t, rect, _) in header_labels_all(&h) {
                assert!(
                    rect.right() <= screen.right() + 0.5,
                    "{size:?}: {t:?} runs off the right edge {rect:?}"
                );
            }
        }
    }

    fn disks_hub(rows: Vec<bench_disks::Row>) -> Hub {
        let mut shown = hub();
        shown.search.clear();
        shown.disks.available = true;
        shown.disks.open = true;
        shown.disks.rows = rows;
        shown
    }

    fn enabled(h: &Harness<'_, Hub>, label: &str) -> Vec<bool> {
        use egui_kittest::kittest::{NodeT, Queryable};
        h.get_all_by_label(label).map(|n| !n.accesskit_node().is_disabled()).collect()
    }

    #[test]
    fn an_auto_mounted_disk_can_be_unmounted_and_forgotten_while_the_list_refreshes() {
        let auto_mounted = bench_disks::Row {
            known: true,
            auto: true,
            path: Some("/media/bench/windows_4cc42aac".into()),
            mountpoint: Some("/media/bench/windows_4cc42aac".into()),
            mounted_ro: true,
            ..disk_rows()[2].clone()
        };
        let mut shown = disks_hub(vec![auto_mounted]);
        shown.disks.busy = true;
        let h = render(shown, [1280.0, 800.0]);
        assert_eq!(enabled(&h, "unmount"), [true]);
        assert_eq!(enabled(&h, "forget"), [true]);
        assert_eq!(enabled(&h, "open"), [true]);
    }

    #[test]
    fn a_dirty_read_only_disk_shows_its_writes_switch_disabled_with_the_reason() {
        for size in [[1280.0, 800.0], [390.0, 844.0]] {
            let dirty = bench_disks::Row { writable: true, ..disk_rows()[0].clone() };
            let mut h = render(disks_hub(vec![dirty]), size);
            let text = painted(&h);
            assert!(text.contains("allow writes: needs a clean disk"), "{size:?}: {text}");
            assert_eq!(enabled(&h, "allow writes: needs a clean disk"), [false], "{size:?}");
            assert_eq!(enabled(&h, "unmount"), [true], "{size:?}");
            let image = h.render().unwrap();
            let dir = std::env::var("BENCH_SHOTS")
                .unwrap_or_else(|_| std::env::temp_dir().display().to_string());
            image.save(format!("{dir}/dirty-switch-{}x{}.png", size[0], size[1])).unwrap();
        }
    }

    fn header_labels_all(h: &Harness<'_, Hub>) -> Vec<(String, Rect, usize)> {
        fn walk(s: &egui::Shape, out: &mut Vec<(String, Rect, usize)>) {
            match s {
                egui::Shape::Text(t) => {
                    let rect = t.galley.rect.translate(t.pos.to_vec2());
                    out.push((t.galley.text().to_lowercase(), rect, t.galley.rows.len()));
                }
                egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                _ => {}
            }
        }
        let mut all = Vec::new();
        for c in &h.output().shapes {
            if c.clip_rect.width() > 0.0 {
                walk(&c.shape, &mut all);
            }
        }
        all
    }

    #[test]
    fn the_disks_tab_shows_only_on_the_image() {
        let mut hub = hub();
        hub.search.clear();
        let h = render(hub, [1280.0, 800.0]);
        assert!(!header_labels(&h).iter().any(|(t, _, _)| t == "disks"));
    }

    #[test]
    fn settings_show_secure_boot_and_the_enrol_steps_on_phone_and_desktop() {
        use crate::image::{Key, SecureBoot};
        use crate::machine::gpu::tests::virtio;
        for (key, want, on_system) in [
            (Key::Enrolled, "on, key enrolled", false),
            (Key::NotEnrolled, "on, key not enrolled", false),
            (Key::NotEnrolled, "on, key not enrolled", true),
        ] {
            for size in [[1280.0, 800.0], [390.0, 844.0], [412.0, 900.0]] {
                let mut shown = if on_system { system_hub(virtio("default"), true) } else { hub() };
                shown.search.clear();
                shown.settings_open = true;
                shown.gpu = "bench-suite: gpu llvmpipe (LLVM 19.1.7, 256 bits) | backend Vulkan | type Cpu | driver llvmpipe Mesa 25.0.7".into();
                shown.secure_boot = Some(SecureBoot { on: true, key });
                let mut h = render(shown, size);
                let text = painted(&h);
                assert!(text.contains("secure boot") && text.contains(want), "{size:?}: {text}");
                assert_eq!(
                    text.contains("enroll key from disk"),
                    key == Key::NotEnrolled,
                    "{size:?}: {text}"
                );
                let screen = Rect::from_min_size(Pos2::ZERO, size.into());
                let modal = ["settings", "secure boot", "renderer", "done", "source on disk"];
                let mut seen = 0;
                for (t, rect, _) in header_labels_all(&h) {
                    let in_modal = modal.contains(&t.as_str())
                        || t.starts_with("on, key")
                        || t.contains("enroll key from disk")
                        || t.starts_with("llvmpipe");
                    if !in_modal {
                        continue;
                    }
                    seen += 1;
                    assert!(
                        screen.contains_rect(rect.shrink(0.5)),
                        "{size:?}: {t:?} leaves the screen {rect:?}"
                    );
                }
                assert!(seen >= 6, "{size:?}: only {seen} settings labels");
                let image = h.render().unwrap();
                let dir = std::env::var("BENCH_SHOTS")
                    .unwrap_or_else(|_| std::env::temp_dir().display().to_string());
                image
                    .save(format!(
                        "{dir}/secureboot-{key:?}{}-{}x{}.png",
                        if on_system { "-system" } else { "" },
                        size[0],
                        size[1]
                    ))
                    .unwrap();
            }
        }
    }

    fn system_hub(gpus: crate::machine::Gpus, image: bool) -> Hub {
        let mut shown = hub();
        shown.search.clear();
        shown.disks.available = image;
        shown.system.open = true;
        shown.system.facts = Some(crate::machine::tests::desktop_facts());
        shown.system.gpus = Some(gpus);
        shown
    }

    #[test]
    fn the_system_tab_fits_phone_and_desktop() {
        use crate::machine::gpu::tests::{virtio, workstation};
        let cases = [("system", workstation(), false), ("system-vm-safe", virtio("safe"), true)];
        for (name, gpus, image) in cases {
            for size in [[1280.0, 800.0], [390.0, 844.0], [412.0, 900.0]] {
                let mut h = render(system_hub(gpus.clone(), image), size);
                let shot = h.render().unwrap();
                let dir = std::env::var("BENCH_SHOTS")
                    .unwrap_or_else(|_| std::env::temp_dir().display().to_string());
                shot.save(format!("{dir}/{name}-{}x{}.png", size[0], size[1])).unwrap();
                assert_header_fits(&h, size);
                let tall = render(system_hub(gpus.clone(), image), [size[0], 3000.0]);
                let text = painted(&tall);
                let mut want = vec![
                    "system",
                    "copy as text",
                    "amd ryzen threadripper 9960x 24-cores",
                    "24 cores, 48 threads",
                    "avx-512",
                    "62.2 gib",
                    "enp97s0",
                    "10.100.2.34/24",
                    "samsung ssd 9100 pro 4tb",
                ];
                if image {
                    want.extend([
                        "no usable gpu",
                        "safe graphics is on",
                        "llvmpipe",
                        "mount and unmount in disks",
                    ]);
                } else {
                    want.extend([
                        "the apps will use: cuda",
                        "sm_120, 188 sms",
                        "libcuda, cuda 13.0",
                    ]);
                }
                for w in want {
                    assert!(text.contains(w), "{name} {size:?}: no {w:?} in {text}");
                }
                let screen = Rect::from_min_size(Pos2::ZERO, vec2(size[0], 3000.0));
                for (t, rect, _) in header_labels_all(&tall) {
                    assert!(
                        rect.right() <= screen.right() + 0.5,
                        "{name} {size:?}: {t:?} runs off the right edge {rect:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn copy_as_text_puts_the_whole_report_on_the_clipboard() {
        use crate::machine::gpu::tests::virtio;
        use egui_kittest::kittest::Queryable;
        let mut h = render(system_hub(virtio("safe"), true), [1280.0, 800.0]);
        h.state_mut().gpu = "bench-suite: gpu llvmpipe | backend Vulkan".into();
        h.get_by_label("copy as text").click();
        h.step();
        let copied = h
            .output()
            .platform_output
            .commands
            .iter()
            .find_map(|c| match c {
                egui::OutputCommand::CopyText(t) => Some(t.clone()),
                _ => None,
            })
            .expect("nothing copied");
        for want in [
            "CPU\n",
            "GPU\n",
            "RAM\n",
            "NET\n",
            "DISKS\n",
            "safe graphics",
            "launcher   gpu llvmpipe",
        ] {
            assert!(copied.contains(want), "no {want:?} in {copied}");
        }
    }

    fn stick_drive(id: &str, size: u64, mount: &str, label: &str) -> crate::stick::plan::Drive {
        use crate::stick::plan::{Drive, Volume};
        Drive {
            id: id.into(),
            device: format!("/dev/{id}"),
            model: "SanDisk Ultra Fit".into(),
            size,
            bus: "USB".into(),
            removable: true,
            volumes: vec![Volume {
                mount: mount.into(),
                label: label.into(),
                free: Some(size / 3),
            }],
            holds: Vec::new(),
            users: Vec::new(),
        }
    }

    fn stick_in(name: &str) -> crate::stick::Stick {
        use crate::stick::fetch::Image;
        use crate::stick::writer::{Phase, Verified};
        use crate::stick::{Source, Step, Stick};
        let image = Image {
            tag: "v0.11.0".into(),
            name: "bench-suite-usb-v0.11.0.img.zst".into(),
            url: "https://example.invalid/i".into(),
            bytes: 1_053_460_724,
            sha256: None,
            sha256_url: None,
            page: "https://example.invalid/r".into(),
        };
        let mut s = Stick::default();
        s.enabled = true;
        s.release = Some(Ok(Some(image)));
        s.source = Source::Release;
        s.drives = vec![
            stick_drive("sda", 32_000_000_000, "/run/media/me/PHOTOS", "PHOTOS"),
            stick_drive("sdb", 16_000_000_000, "/run/media/me/BENCH", ""),
        ];
        s.image = Some("bench-suite-usb-v0.11.0.img.zst".into());
        s.unpacked = Some(1_823_000_000);
        match name {
            "idle" => {}
            "downloading" => s.step = Step::Downloading { done: 412_000_000, total: 1_053_460_724 },
            "choosing" => {
                s.step = Step::Choosing;
                s.choose("sdb");
            }
            "confirm" => {
                s.step = Step::Choosing;
                s.choose("sdb");
                s.ask_confirm();
            }
            "writing" => {
                s.choose("sdb");
                s.step = Step::Writing {
                    phase: Phase::Verifying,
                    done: 900_000_000,
                    total: 1_823_000_000,
                }
            }
            "done" => {
                s.step = Step::Done(Verified { bytes: 1_823_000_000, sha256: "ab".repeat(32) })
            }
            "failed" => {
                s.step = Step::Failed("the drive refused the write: Input/output error".into())
            }
            "phone" => s.phone = true,
            _ => unreachable!(),
        }
        s
    }

    #[test]
    fn the_usb_stick_panel_fits_phone_and_desktop_in_every_state() {
        use crate::machine::gpu::tests::workstation;
        let wants = [
            ("idle", "make a bootable usb stick", "v0.11.0"),
            ("downloading", "392.9 mib", "stop"),
            ("choosing", "sandisk ultra fit", "continue"),
            ("confirm", "this erases the drive", "write"),
            ("writing", "reading back", "do not unplug"),
            ("done", "verified", "open the docs page"),
            ("failed", "not done", "start over"),
            ("phone", "cannot write to drives", "download page"),
        ];
        for (state, a, b) in wants {
            for size in [[1280.0, 1500.0], [390.0, 2400.0]] {
                let mut shown = system_hub(workstation(), false);
                shown.system.stick = stick_in(state);
                let mut h = render(shown, size);
                let text = painted(&h).to_lowercase();
                assert!(text.contains(a) && text.contains(b), "{state} {size:?}: {text}");
                let screen = Rect::from_min_size(Pos2::ZERO, vec2(size[0], size[1]));
                for (t, rect, _) in header_labels_all(&h) {
                    assert!(
                        rect.right() <= screen.right() + 0.5,
                        "{state} {size:?}: {t:?} runs off the right edge {rect:?}"
                    );
                }
                let dir = std::env::var("BENCH_SHOTS")
                    .unwrap_or_else(|_| std::env::temp_dir().display().to_string());
                h.render()
                    .unwrap()
                    .save(format!("{dir}/stick-{state}-{}x{}.png", size[0], size[1]))
                    .unwrap();
            }
        }
    }

    #[test]
    fn the_usb_stick_panel_is_absent_on_the_image() {
        use crate::machine::gpu::tests::workstation;
        let mut shown = system_hub(workstation(), true);
        shown.system.stick = stick_in("idle");
        shown.system.stick.enabled = false;
        let h = render(shown, [1280.0, 1500.0]);
        assert!(!painted(&h).to_lowercase().contains("bootable usb stick"));
    }
}
