use std::path::{Path, PathBuf};

pub const FILE: &str = "config.toml";

const KEYS: [(&str, &str); 8] = [
    ("log.level", "info"),
    ("log.max_bytes", ""),
    ("log.keep", "5"),
    ("log.run_bytes", ""),
    ("source.keep", "1"),
    ("filter", "all"),
    ("agent.open", "0"),
    ("recent.<tool>", ""),
];

pub fn path() -> PathBuf {
    crate::install::base_dir().join(FILE)
}

fn clean(text: &str) -> String {
    text.lines()
        .map(|l| l.split('#').next().unwrap_or("").trim().to_string())
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn parse(text: &str) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for line in clean(text).lines() {
        let (key, value) = line.split_once('=').ok_or_else(|| format!("no = in {line:?}"))?;
        let key = key.trim().to_string();
        if !KEYS.iter().any(|(k, _)| *k == key) && !key.starts_with("recent.") {
            return Err(format!("unknown setting {key:?}"));
        }
        let value = value.trim();
        let value = value
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .or_else(|| value.strip_prefix("'").and_then(|v| v.strip_suffix("'")))
            .unwrap_or(value)
            .to_string();
        if key == "log.level" && crate::log::parse_level(&value).is_none() {
            return Err(format!("log.level {value:?} is not error, warn, info, debug or trace"));
        }
        if (key == "log.max_bytes" || key == "log.keep" || key == "log.run_bytes")
            && !(value.is_empty() || value.parse::<u64>().is_ok())
        {
            return Err(format!("{key} {value:?} is not a number"));
        }
        if key == "filter" && !matches!(value.as_str(), "all" | "installed" | "updates" | "missing") {
            return Err(format!("filter {value:?} is not all, installed, updates or missing"));
        }
        out.push((key, value));
    }
    Ok(out)
}

pub fn render(pairs: &[(String, String)]) -> String {
    let mut out = String::new();
    for (key, value) in pairs {
        out.push_str(&format!("{key} = {value}\n"));
    }
    out
}

pub fn read() -> Vec<(String, String)> {
    parse(&std::fs::read_to_string(path()).unwrap_or_default()).unwrap_or_default()
}

pub fn write(pairs: &[(String, String)]) -> Result<(), String> {
    let path = path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, render(pairs)).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn get(key: &str) -> Result<Option<String>, String> {
    let key = key.to_string();
    Ok(read().into_iter().find(|(k, _)| *k == key).map(|(_, v)| v))
}

pub fn export(to: &Path) -> Result<(), String> {
    let text = std::fs::read_to_string(path()).map_err(|e| format!("{}: {e}", path().display()))?;
    std::fs::write(to, text).map_err(|e| format!("{}: {e}", to.display()))
}

pub fn import(from: &Path) -> Result<(), String> {
    let text = std::fs::read_to_string(from).map_err(|e| format!("{}: {e}", from.display()))?;
    let pairs = parse(&text)?;
    let mut all = read();
    for (key, value) in pairs {
        all.retain(|(k, _)| *k != key);
        all.push((key, value));
    }
    all.sort_by(|a, b| a.0.cmp(&b.0));
    write(&all)
}

pub fn set(key: &str, value: &str) -> Result<(), String> {
    let mut all = read();
    all.retain(|(k, _)| k != key);
    let parsed = parse(&format!("{key} = {value}\n"))?;
    let value = parsed.into_iter().next().map(|(_, v)| v).unwrap_or_else(|| value.to_string());
    all.push((key.to_string(), value));
    all.sort_by(|a, b| a.0.cmp(&b.0));
    write(&all)
}

pub fn known() -> Vec<&'static str> {
    KEYS.iter().map(|(k, _)| *k).filter(|k| !k.starts_with("recent.")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::ENV_LOCK as LOCK;

    fn scratch(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("bench-config-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    use std::fs;

    #[test]
    fn known_keys_read_and_unknown_ones_are_named() {
        let got = parse("log.level = \"debug\" # comment\nsource.keep = 0\n").unwrap();
        assert_eq!(got, vec![("log.level".into(), "debug".into()), ("source.keep".into(), "0".into())]);
        let err = parse("log.levle = \"info\"").unwrap_err();
        assert!(err.contains("log.levle"), "{err}");
        assert!(parse("log.level = nope").is_err());
        assert!(parse("log.max_bytes = lots").is_err());
        assert!(parse("filter = sideways").is_err());
    }

    #[test]
    fn set_keeps_the_other_settings_and_replaces_the_old_value() {
        let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let root = scratch("set");
        unsafe {
            std::env::set_var(crate::log::ENV_ROOT, &root);
        }
        write(&[("log.level".to_string(), "info".to_string())]).unwrap();
        set("source.keep", "0").unwrap();
        set("source.keep", "1").unwrap();
        let text = fs::read_to_string(path()).unwrap();
        assert!(
            text.contains("source.keep = 1") && text.contains("log.level = info"),
            "the file held {text:?}"
        );
        assert_eq!(get("source.keep").unwrap().as_deref(), Some("1"));
        assert_eq!(get("nothing.here").unwrap(), None);
        unsafe {
            std::env::remove_var(crate::log::ENV_ROOT);
        }
        let _ = fs::remove_dir_all(&root);
    }
}