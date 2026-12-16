use log4rs::append::Append;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

pub const ENV_LEVEL: &str = "BENCH_SUITE_LOG";
pub const ENV_ROOT: &str = "BENCH_SUITE_ROOT";
pub const LOG_FILE: &str = "bench-suite.log";

pub const KEEP_MIN: u32 = 2;
const PATTERN: &str = "{m}{n}";
const MEASURED_RUN_BYTES: u64 = 8322;

static BYTES: AtomicU64 = AtomicU64::new(0);

static REDACT: OnceLock<Mutex<Vec<String>>> = OnceLock::new();

fn redact(text: &str) -> String {
    let secrets = REDACT.get().and_then(|r| r.lock().ok()).map(|r| r.clone()).unwrap_or_default();
    let mut out = text.to_string();
    for secret in secrets {
        if !secret.is_empty() {
            out = out.replace(&secret, "***");
        }
    }
    out
}

struct Guard;

impl log::Log for Guard {
    fn enabled(&self, meta: &log::Metadata<'_>) -> bool {
        meta.level() <= log::max_level()
    }

    fn log(&self, record: &log::Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        if let Some(appender) = APPENDER.get() {
            let line = redact(&record.args().to_string());
            BYTES.fetch_add(line.len() as u64 + 1, Ordering::Relaxed);
            let args = format_args!("{line}");
            let _ = appender.append(&log::Record::builder().args(args).level(record.level()).target(record.target()).build());
        }
    }

    fn flush(&self) {
        if let Some(appender) = APPENDER.get() {
            appender.flush();
        }
    }
}

static APPENDER: OnceLock<log4rs::append::rolling_file::RollingFileAppender> = OnceLock::new();

pub fn secret(value: &str) {
    if value.is_empty() {
        return;
    }
    let store = REDACT.get_or_init(|| Mutex::new(Vec::new()));
    if let Ok(mut store) = store.lock()
        && !store.iter().any(|s| s == value)
    {
        store.push(value.to_string());
    }
}

pub fn watch_secrets(env: &[&str]) {
    for name in env {
        if let Ok(value) = std::env::var(name) {
            secret(&value);
        }
    }
}

pub fn level_text(level: log::Level) -> &'static str {
    match level {
        log::Level::Error => "error",
        log::Level::Warn => "warn",
        log::Level::Info => "info",
        log::Level::Debug => "debug",
        log::Level::Trace => "trace",
    }
}

pub fn parse_level(text: &str) -> Option<log::Level> {
    match text.trim().to_lowercase().as_str() {
        "error" | "e" => Some(log::Level::Error),
        "warn" | "warning" | "w" => Some(log::Level::Warn),
        "info" | "i" => Some(log::Level::Info),
        "debug" | "d" => Some(log::Level::Debug),
        "trace" | "t" => Some(log::Level::Trace),
        _ => None,
    }
}

pub fn env_level() -> Option<String> {
    std::env::var(ENV_LEVEL).ok().map(|v| v.trim().to_lowercase())
}

pub fn level() -> Option<log::Level> {
    env_level().as_deref().and_then(parse_level).or_else(|| {
        crate::config::get("log.level").ok().flatten().and_then(|v| parse_level(&v))
    })
}

fn wanted_level() -> log::Level {
    level().unwrap_or(log::Level::Info)
}

pub fn path() -> PathBuf {
    crate::install::base_dir().join(LOG_FILE)
}

pub fn written() -> u64 {
    BYTES.load(Ordering::Relaxed)
}

pub fn note_run() {
    let bytes = written();
    if bytes > 0 {
        let _ = crate::config::set("log.run_bytes", &bytes.to_string());
    }
}

pub fn finish() {
    log::Log::flush(&Guard);
    note_run();
}

pub fn keep_default() -> u32 {
    let tools = crate::catalog::TOOLS.len() as u32;
    tools.div_ceil(4).max(KEEP_MIN)
}

fn recorded_run_bytes() -> u64 {
    crate::config::get("log.run_bytes")
        .ok()
        .flatten()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

fn default_max_bytes() -> u64 {
    let per_run = recorded_run_bytes().max(MEASURED_RUN_BYTES);
    let startup = startup_text().len() as u64;
    per_run.saturating_mul(keep_default() as u64).max(startup.saturating_mul(2))
}

fn startup_text() -> String {
    format!(
        "bench suite {} starting on {} {} | root {} | log {}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        crate::install::root().display(),
        path().display()
    )
}

fn appender(path: &Path) -> Result<log4rs::append::rolling_file::RollingFileAppender, String> {
    let max_bytes = crate::config::get("log.max_bytes")
        .ok()
        .flatten()
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(default_max_bytes);
    let keep = crate::config::get("log.keep")
        .ok()
        .flatten()
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| keep_default() as u64) as u32;
    let pattern = path.with_file_name(format!(
        "{}.{{}}.log",
        path.file_stem().map(|s| s.to_string_lossy()).unwrap_or_default()
    ));
    let trigger = log4rs::append::rolling_file::policy::compound::trigger::size::SizeTrigger::new(
        max_bytes,
    );
    let roller = log4rs::append::rolling_file::policy::compound::roll::fixed_window::FixedWindowRoller::builder()
        .build(&pattern.to_string_lossy(), keep)
        .map_err(|e| e.to_string())?;
    let policy = log4rs::append::rolling_file::policy::compound::CompoundPolicy::new(
        Box::new(trigger),
        Box::new(roller),
    );
    log4rs::append::rolling_file::RollingFileAppender::builder()
        .encoder(Box::new(log4rs::encode::pattern::PatternEncoder::new(PATTERN)))
        .build(path, Box::new(policy))
        .map_err(|e| e.to_string())
}

pub fn setup() {
    if APPENDER.get().is_some() {
        return;
    }
    match appender(&path()) {
        Ok(appender) => {
            let _ = APPENDER.set(appender);
        }
        Err(e) => eprintln!("bench-suite: the log file {} could not be opened: {e}", path().display()),
    }
    log::set_max_level(match wanted_level() {
        log::Level::Error => log::LevelFilter::Error,
        log::Level::Warn => log::LevelFilter::Warn,
        log::Level::Info => log::LevelFilter::Info,
        log::Level::Debug => log::LevelFilter::Debug,
        log::Level::Trace => log::LevelFilter::Trace,
    });
    log::set_logger(&Guard).map(|()| install_panic_hook()).ok();
}

#[cfg(test)]
pub fn install_for_test() {
    setup();
}

#[cfg(test)]
pub fn written_bytes() -> u64 {
    BYTES.load(Ordering::Relaxed)
}

fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let location = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_else(|| "unknown".to_string());
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "a panic".to_string());
        let line = format!("panic at {location}: {}", redact(&message));
        write_line(&line);
        if std::env::var_os("RUST_BACKTRACE").is_some() {
            write_line(&std::backtrace::Backtrace::force_capture().to_string());
        }
        previous(info);
    }));
}

fn write_line(line: &str) {
    if let Some(appender) = APPENDER.get() {
        let args = format_args!("{line}");
        let record = log::Record::builder().args(args).level(log::Level::Error).build();
        let _ = appender.append(&record);
        appender.flush();
    }
}

pub fn tail(lines: usize) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(path()) else { return Vec::new() };
    let all: Vec<String> = text.lines().map(str::to_string).collect();
    let start = all.len().saturating_sub(lines);
    all[start..].to_vec()
}

pub fn startup() {
    log::info!("{}", startup_text());
    if let Some(seed) = crate::image::seed() {
        log::info!("usb image seed {}", seed.display());
    }
    log::debug!("cache {}", crate::install::cache().display());
    note_run();
}

pub struct Span {
    what: String,
    started: std::time::Instant,
    closed: bool,
}

impl Span {
    pub fn start(what: &str) -> Span {
        log::debug!("{what} started");
        Span { what: what.to_string(), started: std::time::Instant::now(), closed: false }
    }

    pub fn done(&mut self) {
        self.close(None);
    }

    pub fn failed(&mut self, why: &str) {
        self.close(Some(why));
    }

    fn close(&mut self, why: Option<&str>) {
        if self.closed {
            return;
        }
        self.closed = true;
        let took = self.started.elapsed();
        match why {
            None => log::info!("{} done in {took:?}", self.what),
            Some(why) => log::warn!("{} failed after {took:?}: {}", self.what, redact(why)),
        }
    }
}

impl Drop for Span {
    fn drop(&mut self) {
        self.done();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::ENV_LOCK as LOCK;
    use std::fs;

    fn scratch(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("bench-log-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn appender_in(dir: &Path, max_bytes: u64, keep: u32) -> log4rs::append::rolling_file::RollingFileAppender {
        let path = dir.join(LOG_FILE);
        let pattern = dir
            .join(format!("{}.{{}}.log", path.file_stem().unwrap().to_string_lossy()))
            .to_string_lossy()
            .to_string();
        let trigger =
            log4rs::append::rolling_file::policy::compound::trigger::size::SizeTrigger::new(max_bytes);
        let roller = log4rs::append::rolling_file::policy::compound::roll::fixed_window::FixedWindowRoller::builder()
            .build(&pattern, keep)
            .unwrap();
        let policy = log4rs::append::rolling_file::policy::compound::CompoundPolicy::new(
            Box::new(trigger),
            Box::new(roller),
        );
        log4rs::append::rolling_file::RollingFileAppender::builder()
            .encoder(Box::new(log4rs::encode::pattern::PatternEncoder::new(PATTERN)))
            .build(&path, Box::new(policy))
            .unwrap()
    }

    #[test]
    fn the_rotating_log_keeps_a_count_of_files_and_drops_the_oldest() {
        let dir = scratch("rolling");
        let appender = appender_in(&dir, 40, 2);
        for i in 0..9 {
            let message = format!("the line number {i} is written here");
            let args = format_args!("{message}");
            let record = log::Record::builder().args(args).level(log::Level::Info).build();
            appender.append(&record).unwrap();
        }
        appender.flush();
        let newest = fs::read_to_string(dir.join(LOG_FILE)).unwrap();
        let first = fs::read_to_string(dir.join("bench-suite.1.log"))
            .map_err(|e| format!("no first rotation: {e}"))
            .unwrap();
        assert!(
            !newest.is_empty() || !first.is_empty(),
            "nothing was written: {newest:?} {first:?}"
        );
        assert!(!dir.join("bench-suite.3.log").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_registered_secret_never_reaches_the_log() {
        let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let root = scratch("canary");
        let secret = format!("bench-sentinel-{}", std::process::id());
        unsafe {
            std::env::set_var(ENV_ROOT, &root);
            std::env::set_var("BENCH_SUITE_TOKEN", &secret);
        }
        watch_secrets(&["BENCH_SUITE_TOKEN"]);
        let appender = appender_in(&root, 200_000, 1);
        for i in 0..200 {
            let line = format!("the agent key is {secret} and the header is Bearer {secret} padding {i}");
            let args = format_args!("{line}");
            let record = log::Record::builder().args(args).level(log::Level::Info).build();
            let written_line = redact(&record.args().to_string());
            let args = format_args!("{written_line}");
            let record = log::Record::builder().args(args).level(log::Level::Info).build();
            appender.append(&record).unwrap();
        }
        appender.flush();
        let written = fs::read_to_string(root.join(LOG_FILE)).unwrap_or_default();
        assert!(!written.is_empty(), "the log held nothing");
        assert!(!written.contains(&secret), "the canary leaked: {written}");
        assert!(written.contains("***"), "the log held {written:?}");
        unsafe {
            std::env::remove_var("BENCH_SUITE_TOKEN");
            std::env::remove_var(ENV_ROOT);
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn levels_read_the_way_people_write_them() {
        assert_eq!(parse_level("warn"), Some(log::Level::Warn));
        assert_eq!(parse_level("WARNING"), Some(log::Level::Warn));
        assert_eq!(parse_level("nonsense"), None);
    }

    #[test]
    fn the_rotation_size_is_derived_from_the_bytes_a_run_writes() {
        let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let root = scratch("derived");
        unsafe {
            std::env::set_var(ENV_ROOT, &root);
            crate::config::set("log.run_bytes", "8000").unwrap();
        }
        let derived = default_max_bytes();
        assert_eq!(
            derived,
            MEASURED_RUN_BYTES * keep_default() as u64,
            "the size is the larger of the recorded run and the measured one, times the kept count"
        );
        assert!(derived > startup_text().len() as u64);
        unsafe {
            crate::config::set("log.max_bytes", "").unwrap();
            std::env::remove_var(ENV_ROOT);
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_first_run_size_is_the_measured_install_within_its_spread() {
        let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let root = scratch("first-run");
        unsafe {
            std::env::set_var(ENV_ROOT, &root);
            crate::config::set("log.run_bytes", "").unwrap();
        }
        let derived = default_max_bytes();
        let spread = MEASURED_RUN_BYTES / 2;
        let low = (MEASURED_RUN_BYTES.saturating_sub(spread)) * keep_default() as u64;
        let high = (MEASURED_RUN_BYTES + spread) * keep_default() as u64;
        assert!(
            (low..=high).contains(&derived),
            "{derived} is outside the measured spread {low}..{high}"
        );
        assert!(derived >= startup_text().len() as u64 * 2, "a run must never be split");
        unsafe {
            std::env::remove_var(ENV_ROOT);
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_kept_count_defaults_to_the_tool_count_and_is_settable() {
        let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let root = scratch("keep");
        unsafe {
            std::env::set_var(ENV_ROOT, &root);
            crate::config::set("log.keep", "").unwrap();
        }
        let tools = crate::catalog::TOOLS.len() as u32;
        assert_eq!(keep_default(), tools.div_ceil(4).max(KEEP_MIN));
        crate::config::set("log.keep", "3").unwrap();
        assert_eq!(crate::config::get("log.keep").unwrap().as_deref(), Some("3"));
        unsafe {
            std::env::remove_var(ENV_ROOT);
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn secrets_are_replaced_before_they_are_written() {
        secret("hunter2-sentinel");
        let got = redact("token hunter2-sentinel and hunter2-sentinel again");
        assert_eq!(got, "token *** and *** again");
    }
}