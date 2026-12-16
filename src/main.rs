#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]

mod agent;
mod app;
mod catalog;
mod cli;
mod config;
mod disks;
mod docs;
mod guides;
mod image;
mod install;
mod launcher;
mod log;
mod machine;
mod page;
mod skills;
mod source;
mod stick;
mod system;
mod view;

fn stick_helper(args: &[String]) -> Option<i32> {
    (args.first().map(String::as_str) == Some(stick::HELPER_FLAG))
        .then(|| stick::run_helper(&args[1..]))
}

#[cfg(test)]
pub(crate) mod test_support {
    use std::sync::Mutex;

    pub static ENV_LOCK: Mutex<()> = Mutex::new(());
}

#[cfg(test)]
pub(crate) static GPU_INSTANCE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn main() -> eframe::Result<()> {
    log::setup();
    log::watch_secrets(&["GITHUB_TOKEN", "GH_TOKEN", "OPENAI_API_KEY", "BENCH_SUITE_TOKEN"]);
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = cli::run(&args) {
        log::finish();
        std::process::exit(code);
    }
    if let Some(code) = agent::run_helper().or_else(machine::run_report).or_else(|| stick_helper(&args)) {
        log::finish();
        std::process::exit(code);
    }
    log::startup();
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
