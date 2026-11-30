use crate::engine::{Engine, EngineError};
use crate::model::Registry;
use crate::probe;
use crate::udisks::{DIRTY_KEY, Udisks2};
use std::io::{BufRead, Write};
use std::time::Duration;

const USAGE: &str = "bench-disks: remembers the PC's disks by filesystem UUID

  bench-disks run                     mount the known disks, then follow udisks2
  bench-disks scan                    mount the known disks once
  bench-disks list [--json]           every disk and what is known about it
  bench-disks mount UUID [PATH]       mount and remember (read-only until writes are allowed)
  bench-disks unmount UUID
  bench-disks writes UUID on|off      allow or stop writes, remounting if mounted
  bench-disks path UUID PATH          the folder it mounts at
  bench-disks auto UUID on|off        mount it by itself when it is plugged in
  bench-disks forget UUID             unmount and remove it from the registry
  bench-disks unlock UUID             read a LUKS passphrase from stdin and unlock read-only
  bench-disks tools UUID|none         keep tool data in a folder on that disk
  bench-disks probe DEVICE            print BENCH_DISKS_DIRTY for udev (root)
";

fn engine() -> Result<Engine, EngineError> {
    let backend = Udisks2::connect()?;
    Engine::open(Box::new(backend), Registry::default_path())
}

fn on_off(v: Option<&String>) -> Result<bool, EngineError> {
    match v.map(String::as_str) {
        Some("on") => Ok(true),
        Some("off") => Ok(false),
        _ => Err(EngineError("say on or off".into())),
    }
}

fn need(v: Option<&String>) -> Result<&str, EngineError> {
    v.map(String::as_str).ok_or_else(|| EngineError(USAGE.into()))
}

pub fn run(args: Vec<String>) -> i32 {
    match dispatch(&args) {
        Ok(out) => {
            if !out.is_empty() {
                println!("{out}");
            }
            0
        }
        Err(e) => {
            eprintln!("bench-disks: {e}");
            1
        }
    }
}

fn dispatch(args: &[String]) -> Result<String, EngineError> {
    let cmd = args.first().map(String::as_str).unwrap_or("help");
    let a = args.get(1);
    let b = args.get(2);
    match cmd {
        "run" => follow(),
        "scan" => Ok(engine()?.scan()?.join("\n")),
        "list" => {
            let rows = engine()?.rows()?;
            if b.is_some() || a.is_some_and(|a| a == "--json") {
                return serde_json::to_string(&rows).map_err(|e| EngineError(e.to_string()));
            }
            Ok(rows
                .iter()
                .map(|r| format!("{}  {}  {}  {}", r.uuid, r.fstype, r.name(), r.state()))
                .collect::<Vec<_>>()
                .join("\n"))
        }
        "mount" => {
            let mut e = engine()?;
            let at = e.mount(need(a)?, b.map(String::as_str))?;
            let how = if e.registry.get(need(a)?).is_some_and(|d| d.writable) {
                "writes allowed"
            } else {
                "read-only"
            };
            Ok(format!("mounted at {at}, {how}"))
        }
        "unmount" => engine()?.unmount(need(a)?).map(|m| format!("unmounted {m}")),
        "writes" => engine()?.set_writable(need(a)?, on_off(b)?),
        "path" => engine()?.set_path(need(a)?, need(b)?).map(|p| format!("mounts at {p}")),
        "auto" => engine()?.set_auto(need(a)?, on_off(b)?).map(|()| String::new()),
        "forget" => engine()?.forget(need(a)?).map(|p| format!("forgot the disk at {p}")),
        "unlock" => {
            let mut pass = String::new();
            std::io::stdin().lock().read_line(&mut pass)?;
            let pass = pass.trim_end_matches(['\n', '\r']);
            engine()?.unlock(need(a)?, pass).map(|()| "unlocked read-only".into())
        }
        "tools" => {
            let uuid = need(a)?;
            let dir = engine()?.set_tools((uuid != "none").then_some(uuid))?;
            Ok(dir.unwrap_or_else(|| "tool data stays in the home folder".into()))
        }
        "probe" => {
            let dev = need(a)?;
            let fstype = b.map(String::as_str).unwrap_or("ext4");
            let mut f = std::fs::File::open(dev)?;
            let dirty = probe::dirty(fstype, &mut f).unwrap_or(false);
            Ok(format!("{DIRTY_KEY}={}", u8::from(dirty)))
        }
        _ => Ok(USAGE.trim_end().into()),
    }
}

fn say(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

fn follow() -> Result<String, EngineError> {
    let backend = Udisks2::connect()?;
    let conn = backend.connection().clone();
    let mut engine = Engine::open(Box::new(backend), Registry::default_path())?;
    say("bench-disks: started");
    for line in engine.scan()? {
        say(&format!("bench-disks: {line}"));
    }
    let om = zbus::blocking::fdo::ObjectManagerProxy::builder(&conn)
        .destination("org.freedesktop.UDisks2")
        .and_then(|b| b.path("/org/freedesktop/UDisks2"))
        .and_then(|b| b.build())
        .map_err(|e| EngineError(e.to_string()))?;
    let (tx, rx) = std::sync::mpsc::channel();
    let added = om.receive_interfaces_added().map_err(|e| EngineError(e.to_string()))?;
    let removed = om.receive_interfaces_removed().map_err(|e| EngineError(e.to_string()))?;
    let tx2 = tx.clone();
    std::thread::spawn(move || {
        for _ in added {
            if tx.send(()).is_err() {
                break;
            }
        }
    });
    std::thread::spawn(move || {
        for _ in removed {
            if tx2.send(()).is_err() {
                break;
            }
        }
    });
    while rx.recv().is_ok() {
        while rx.recv_timeout(Duration::from_millis(500)).is_ok() {}
        match engine.scan() {
            Ok(lines) => lines.iter().for_each(|l| say(&format!("bench-disks: {l}"))),
            Err(e) => say(&format!("bench-disks: scan failed: {e}")),
        }
    }
    Ok("udisks2 went away".into())
}
