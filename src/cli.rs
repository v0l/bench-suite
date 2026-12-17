use std::path::Path;

const HELP: &str = "\
bench suite commands:
  bench-suite log path                print the log file path
  bench-suite log tail [N]            the last N lines of the log, default 40
  bench-suite log export OUT [N]      copy the last N lines to OUT, default 4000
  bench-suite log-export FOLDER       a copy of every log and the settings for a bug report
  bench-suite log level [LEVEL]       print or set the log level
  bench-suite config list             every setting and its value
  bench-suite config get KEY          one setting
  bench-suite config set KEY VALUE    change one setting
  bench-suite config export FILE      copy every setting to FILE
  bench-suite config import FILE      read settings from FILE into the store
  bench-suite --system-report         the machine report
  bench-suite --version               the suite version

BENCH_SUITE_ROOT puts every file the suite writes under one folder.
BENCH_SUITE_LOG sets the level: error, warn, info, debug or trace.";

fn json(text: &str) -> String {
    format!("{{\"text\":{}}}", serde_json::Value::String(text.to_string()))
}

fn print(text: &str, as_json: bool) {
    if as_json {
        println!("{}", json(text));
    } else {
        println!("{text}");
    }
}

pub fn run(args: &[String]) -> Option<i32> {
    let command = args.first()?.as_str();
    let as_json = args.iter().any(|a| a == "--json");
    let rest: Vec<String> = args.iter().skip(1).filter(|a| *a != "--json").cloned().collect();
    let code = match command {
        "log" => log_command(&rest, as_json),
        "config" => config_command(&rest, as_json),
        "log-export" => match rest.first() {
            None => {
                eprintln!("bench-suite: log-export needs a folder");
                2
            }
            Some(dir) => match export_bundle(Path::new(dir)) {
                Ok(()) => {
                    print(&format!("the logs and settings are in {dir}"), as_json);
                    0
                }
                Err(e) => {
                    eprintln!("bench-suite: {e}");
                    1
                }
            },
        },
        "--version" | "-V" => {
            print(&format!("bench-suite {}", env!("CARGO_PKG_VERSION")), as_json);
            0
        }
        "--help" | "-h" | "help" => {
            print(HELP, as_json);
            0
        }
        _ => {
            eprintln!("bench-suite: unknown command {command:?}\n{HELP}");
            2
        }
    };
    Some(code)
}

fn log_command(args: &[String], as_json: bool) -> i32 {
    let what = args.first().map(String::as_str).unwrap_or("path");
    match what {
        "path" => {
            print(&crate::log::path().display().to_string(), as_json);
            0
        }
        "tail" => {
            let count = args.get(1).and_then(|n| n.parse().ok()).unwrap_or(40);
            let lines = crate::log::tail(count);
            print(&lines.join("\n"), as_json);
            0
        }
        "export" => {
            let Some(out) = args.get(1) else {
                eprintln!("bench-suite: log export needs a file to write");
                return 2;
            };
            let count = args.get(2).and_then(|n| n.parse().ok()).unwrap_or(4000);
            let text = crate::log::tail(count).join("\n");
            if let Err(e) = std::fs::write(out, format!("{text}\n")) {
                eprintln!("bench-suite: could not write {out}: {e}");
                return 1;
            }
            print(&format!("wrote {} lines to {out}", text.lines().count()), as_json);
            0
        }
        "level" => match args.get(1) {
            None => {
                let level = crate::log::level().map(crate::log::level_text).unwrap_or("info");
                print(level, as_json);
                0
            }
            Some(want) => match crate::log::parse_level(want) {
                None => {
                    eprintln!("bench-suite: {want:?} is not error, warn, info, debug or trace");
                    2
                }
                Some(level) => {
                    if let Err(e) = crate::config::set("log.level", crate::log::level_text(level)) {
                        eprintln!("bench-suite: {e}");
                        return 1;
                    }
                    log::info!("log level set to {}", crate::log::level_text(level));
                    print(crate::log::level_text(level), as_json);
                    0
                }
            },
        },
        _ => {
            eprintln!("bench-suite: log takes path, tail, export or level");
            2
        }
    }
}

fn config_command(args: &[String], as_json: bool) -> i32 {
    let what = args.first().map(String::as_str).unwrap_or("list");
    match what {
        "list" => {
            let mut text = String::new();
            for key in crate::config::known() {
                match crate::config::get(key) {
                    Ok(value) => text.push_str(&format!("{key} = {}\n", value.unwrap_or_default())),
                    Err(e) => text.push_str(&format!("# {key}: {e}\n")),
                }
            }
            print(text.trim_end(), as_json);
            0
        }
        "get" => {
            let Some(key) = args.get(1) else {
                eprintln!("bench-suite: config get needs a key");
                return 2;
            };
            match crate::config::get(key) {
                Err(e) => {
                    eprintln!("bench-suite: {e}");
                    1
                }
                Ok(None) => {
                    print("(not set)", as_json);
                    0
                }
                Ok(Some(value)) => {
                    print(&value, as_json);
                    0
                }
            }
        }
        "set" => {
            let (Some(key), Some(value)) = (args.get(1), args.get(2)) else {
                eprintln!("bench-suite: config set needs a key and a value");
                return 2;
            };
            match crate::config::set(key, value) {
                Err(e) => {
                    eprintln!("bench-suite: {e}");
                    1
                }
                Ok(()) => {
                    log::info!("config {} set to {value}", key);
                    print(&format!("{key} = {value}"), as_json);
                    0
                }
            }
        }
        "export" => {
            let Some(to) = args.get(1) else {
                eprintln!("bench-suite: config export needs a file to write");
                return 2;
            };
            match crate::config::export(Path::new(to)) {
                Err(e) => {
                    eprintln!("bench-suite: {e}");
                    1
                }
                Ok(()) => {
                    print(&format!("the settings are in {to}"), as_json);
                    0
                }
            }
        }
        "import" => {
            let Some(from) = args.get(1) else {
                eprintln!("bench-suite: config import needs a file to read");
                return 2;
            };
            match crate::config::import(Path::new(from)) {
                Err(e) => {
                    eprintln!("bench-suite: {e}");
                    1
                }
                Ok(()) => {
                    log::info!("config imported from {}", from);
                    print(&format!("the settings in {from} are in use"), as_json);
                    0
                }
            }
        }
        _ => {
            eprintln!("bench-suite: config takes list, get, set, export or import");
            2
        }
    }
}

pub fn export_bundle(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut text = String::new();
    for entry in std::fs::read_dir(crate::log::path().parent().ok_or("no folder")?)
        .map_err(|e| e.to_string())?
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("bench-suite"))
        .filter(|e| e.path().is_file())
    {
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Ok(bytes) = std::fs::read(entry.path()) {
            text.push_str(&format!("===== {name} =====\n"));
            text.push_str(&String::from_utf8_lossy(&bytes));
            if !text.ends_with('\n') {
                text.push('\n');
            }
        }
    }
    if let Ok(settings) = std::fs::read_to_string(crate::config::path()) {
        text.push_str("===== config.toml =====\n");
        text.push_str(&settings);
    }
    std::fs::write(dir.join("bench-suite-logs.txt"), text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::ENV_LOCK as LOCK;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_help_lists_every_command_and_an_unknown_one_exits() {
        let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        assert!(HELP.contains("log path"));
        assert!(HELP.contains("config get"));
        assert!(HELP.contains("BENCH_SUITE_ROOT"));
        assert!(run(&args(&["log", "path"])).is_some());
        assert!(run(&args(&["log", "sideways"])).is_some());
        assert!(run(&args(&["log"])).is_some());
    }

    #[test]
    fn the_version_flag_is_handled_and_listed() {
        assert!(HELP.contains("--version"));
        assert_eq!(run(&args(&["--version"])), Some(0));
        assert_eq!(run(&args(&["-V"])), Some(0));
    }

    #[test]
    fn the_commands_reach_their_own_branch() {
        let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let root = std::env::temp_dir().join(format!("bench-cli-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        unsafe {
            std::env::set_var(crate::log::ENV_ROOT, &root);
        }
        assert_eq!(run(&args(&["config", "set", "source.keep", "1"])), Some(0));
        assert_eq!(run(&args(&["config", "get", "source.keep"])), Some(0));
        assert_eq!(crate::config::get("source.keep").unwrap().as_deref(), Some("1"));
        assert_eq!(run(&args(&["config", "set", "log.level", "sideways"])), Some(1));
        assert_eq!(run(&args(&["log", "level", "debug"])), Some(0));
        let now = crate::log::level()
            .map(crate::log::level_text)
            .unwrap_or("none");
        assert_eq!(now, "debug", "the level did not take: {now}");
        assert_eq!(run(&args(&["log", "level", "info"])), Some(0));
        let out = root.join("tail.txt");
        assert_eq!(run(&args(&["log", "export", out.to_str().unwrap()])), Some(0));
        assert!(out.is_file());
        let bundle = root.join("bundle");
        assert_eq!(run(&args(&["log-export", bundle.to_str().unwrap()])), Some(0));
        assert!(bundle.join("bench-suite-logs.txt").is_file());
        unsafe {
            std::env::remove_var(crate::log::ENV_ROOT);
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_settings_export_and_import_round_trip() {
        let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let root = std::env::temp_dir().join(format!("bench-config-io-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        unsafe {
            std::env::set_var(crate::log::ENV_ROOT, &root);
        }
        crate::config::set("source.keep", "1").unwrap();
        let out = root.join("settings.toml");
        assert_eq!(run(&args(&["config", "export", out.to_str().unwrap()])), Some(0));
        assert!(out.is_file());
        crate::config::set("source.keep", "0").unwrap();
        assert_eq!(run(&args(&["config", "import", out.to_str().unwrap()])), Some(0));
        assert_eq!(crate::config::get("source.keep").unwrap().as_deref(), Some("1"));
        let bad = root.join("bad.toml");
        std::fs::write(&bad, "nope = 1\n").unwrap();
        assert_eq!(run(&args(&["config", "import", bad.to_str().unwrap()])), Some(1));
        unsafe {
            std::env::remove_var(crate::log::ENV_ROOT);
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_bundle_collects_the_logs_and_the_settings() {
        let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let root = std::env::temp_dir().join(format!("bench-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        unsafe {
            std::env::set_var(crate::log::ENV_ROOT, &root);
        }
        let out = root.join("bundle");
        let made = export_bundle(&out);
        unsafe {
            std::env::remove_var(crate::log::ENV_ROOT);
        }
        assert!(made.is_ok(), "{made:?}");
        assert!(out.join("bench-suite-logs.txt").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }
}