#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]

mod agent;
mod app;
mod catalog;
mod disks;
mod docs;
mod guides;
mod image;
mod install;
mod launcher;
mod machine;
mod page;
mod skills;
mod source;
mod system;
mod view;

#[cfg(test)]
pub(crate) static GPU_INSTANCE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn main() -> eframe::Result<()> {
    if let Some(code) = agent::run_helper().or_else(machine::run_report) {
        std::process::exit(code);
    }
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1120.0, 760.0])
        .with_min_inner_size([420.0, 400.0])
        .with_title("bench suite")
        .with_app_id("bench-suite");
    if let Ok(icon) =
        eframe::icon_data::from_png_bytes(include_bytes!("../assets/icons/bench-suite-256.png"))
    {
        viewport = viewport.with_icon(icon);
    }
    let opts = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native("bench-suite", opts, Box::new(|cc| Ok(Box::new(app::Hub::new(cc)))))
}
