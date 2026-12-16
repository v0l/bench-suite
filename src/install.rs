use crate::catalog::{
    Archive, Package, Target, Tool, VERSIONS_FILE, read_versions, write_versions,
};
use crate::system;
use egui_bench::update::{find_file, replace, unpack};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[cfg(test)]
use std::time::Instant;

static VERSIONS_LOCK: Mutex<()> = Mutex::new(());

pub fn base_dir() -> PathBuf {
    if let Some(root) = std::env::var_os(crate::log::ENV_ROOT) {
        return PathBuf::from(root);
    }
    dirs::data_local_dir()
        .or_else(dirs::config_dir)
        .unwrap_or_else(std::env::temp_dir)
        .join("bench-suite")
}

pub fn root() -> PathBuf {
    base_dir().join("tools")
}

pub fn cache() -> PathBuf {
    if let Some(root) = std::env::var_os(crate::log::ENV_ROOT) {
        return PathBuf::from(root).join("releases");
    }
    dirs::cache_dir()
        .or_else(dirs::data_local_dir)
        .unwrap_or_else(std::env::temp_dir)
        .join("bench-suite")
        .join("releases")
}

pub fn log(tool: &Tool) -> PathBuf {
    let base = cache();
    let base = base.parent().unwrap_or(&base);
    base.join("logs").join(format!("{}.log", tool.name))
}

pub fn home(tool: &Tool) -> PathBuf {
    root().join(tool.name)
}

fn versions_in(dir: &Path) -> Vec<(String, String)> {
    fs::read_to_string(dir.join(VERSIONS_FILE)).map(|t| read_versions(&t)).unwrap_or_default()
}

fn user_versions() -> Vec<(String, String)> {
    versions_in(&root())
}

pub fn versions() -> Vec<(String, String)> {
    let seeded = crate::image::seed().map(versions_in).unwrap_or_default();
    merge(&seeded, &user_versions())
}

fn merge(seed: &[(String, String)], user: &[(String, String)]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> =
        seed.iter().filter(|(n, _)| !user.iter().any(|(u, _)| u == n)).cloned().collect();
    out.extend(user.iter().cloned());
    out
}

fn record(tool: &Tool, version: &str) -> Result<(), String> {
    let _held = VERSIONS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut all = user_versions();
    all.retain(|(n, _)| n != tool.name);
    all.push((tool.name.to_string(), version.to_string()));
    fs::create_dir_all(root()).map_err(|e| e.to_string())?;
    fs::write(root().join(VERSIONS_FILE), write_versions(&all)).map_err(|e| e.to_string())
}

/// Where the Windows installers are kept, so `msiexec /x` can remove what they installed.
fn kept(tool: &Tool) -> PathBuf {
    root().parent().unwrap_or(&root()).join("installers").join(format!("{}.msi", tool.name))
}

/// The copy of `tool` that a system installer put on this machine.
pub fn installed(tool: &Tool) -> Option<PathBuf> {
    crate::catalog::locate(&system::places(tool), tool.bin)
        .filter(|p| system::is_installed_app(p) && !crate::image::seeded(p))
}

/// A copy the suite unpacked into its own folder, as earlier versions and tools without an
/// installer do.
pub fn portable(tool: &Tool) -> Option<PathBuf> {
    portable_in(&root(), crate::image::seed(), tool)
}

fn portable_in(user: &Path, seed: Option<&Path>, tool: &Tool) -> Option<PathBuf> {
    std::iter::once(user).chain(seed).find_map(|base| {
        crate::catalog::locate(&[base.join(tool.name)], tool.bin).filter(|p| p.starts_with(base))
    })
}

pub fn place(
    tool: &Tool,
    target: Target,
    package: &Package,
    version: &str,
    file: &Path,
) -> Result<(), String> {
    let mut span = crate::log::Span::start(&format!("install {} {}", tool.name, version));
    let placed = place_inner(tool, target, package, version, file);
    match &placed {
        Ok(()) => span.done(),
        Err(e) => span.failed(e),
    }
    placed
}

fn place_inner(
    tool: &Tool,
    target: Target,
    package: &Package,
    version: &str,
    file: &Path,
) -> Result<(), String> {
    log::info!("installing {} {} from {}", tool.title, version, package.name);
    match package.archive {
        Archive::Msi => {
            let msi = kept(tool);
            fs::create_dir_all(msi.parent().ok_or("no folder")?).map_err(|e| e.to_string())?;
            fs::copy(file, &msi).map_err(|e| format!("{}: {e}", msi.display()))?;
            system::msi_install(&msi)?;
        }
        Archive::Deb | Archive::Rpm => system::package_install(package.archive, file)?,
        Archive::Dmg => place_dmg(tool, package, file)?,
        Archive::Bare | Archive::TarGz | Archive::Zip => {
            return place_portable(tool, target, package, version, file);
        }
    }
    // a proper install replaces whatever the suite kept in its own folder before
    let _ = crate::launcher::unregister(tool);
    let _ = crate::source::discard_home(&home(tool), true);
    record(tool, version)?;
    let exe = installed(tool)
        .ok_or_else(|| format!("{} was installed but could not be found afterwards", tool.title))?;
    crate::skills::install(tool, &exe, version)?;
    log::info!("installed {} {} with the system installer", tool.title, version);
    Ok(())
}
fn place_dmg(tool: &Tool, package: &Package, file: &Path) -> Result<(), String> {
    let staging = root().join(format!(".{}.unpack", tool.name));
    let _ = fs::remove_dir_all(&staging);
    let placed = unpack(file, &staging).and_then(|()| {
        let apps: Vec<PathBuf> = fs::read_dir(&staging)
            .map_err(|e| e.to_string())?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "app"))
            .collect();
        if apps.is_empty() {
            return Err(format!("no .app in {}", package.name));
        }
        system::app_install(&apps, &system::mac_folders())
    });
    let _ = fs::remove_dir_all(&staging);
    placed
}

/// For a tool with no installer for this machine: unpack it into the suite's own folder and give
/// it a menu entry.
fn place_portable(
    tool: &Tool,
    target: Target,
    package: &Package,
    version: &str,
    file: &Path,
) -> Result<(), String> {
    let into = home(tool);
    let staging = root().join(format!(".{}.unpack", tool.name));
    let _ = fs::remove_dir_all(&staging);
    let placed = unpack(file, &staging).and_then(|()| match package.archive {
        Archive::Bare => replace(&staging.join(&package.name), &into.join(target.exe(tool.bin))),
        _ => {
            let exe = target.exe(tool.bin);
            let main = find_file(&staging, &exe)
                .ok_or_else(|| format!("{exe} is not in {}", package.name))?;
            let folder = main.parent().ok_or("the archive has no folder")?;
            for entry in fs::read_dir(folder).map_err(|e| e.to_string())?.flatten() {
                replace(&entry.path(), &into.join(entry.file_name()))?;
            }
            Ok(())
        }
    });
    let _ = fs::remove_dir_all(&staging);
    placed?;
    record(tool, version)?;
    if let Some(exe) = crate::catalog::locate(&[into], tool.bin) {
        crate::launcher::register(tool, &exe)?;
        crate::skills::install(tool, &exe, version)?;
    }
    log::info!("installed {} {} into {}", tool.title, version, home(tool).display());
    Ok(())
}

/// What uninstalling `tool` will do, for the confirmation.
pub fn removal(tool: &Tool) -> String {
    if installed(tool).is_some() {
        let how = if cfg!(windows) {
            "runs its uninstaller"
        } else if cfg!(target_os = "macos") {
            "deletes its app"
        } else {
            "removes its package"
        };
        format!(
            "This {how}. Your own files are not touched, and you can install it again from here."
        )
    } else {
        format!(
            "This deletes {}. Your own files are not touched, and you can install it again from here.",
            home(tool).display()
        )
    }
}

pub fn keep_source(tool: &Tool, release: &egui_bench::update::Release) -> Option<String> {
    crate::source::keep(&home(tool), tool, release, crate::source::GITHUB)
}

pub fn remove(tool: &Tool, keep_source: bool) -> Result<(), String> {
    let mut span = crate::log::Span::start(&format!("remove {}", tool.name));
    let result = remove_inner(tool, keep_source);
    match &result {
        Ok(()) => span.done(),
        Err(e) => span.failed(e),
    }
    result
}

fn remove_inner(tool: &Tool, keep_source: bool) -> Result<(), String> {
    log::info!("removing {}", tool.title);
    if let Some(exe) = installed(tool) {
        if cfg!(windows) {
            system::msi_remove(&kept(tool))?;
            let _ = fs::remove_file(kept(tool));
        } else if cfg!(target_os = "macos") {
            system::app_remove(&exe)?;
        } else {
            system::package_remove(&exe)?;
        }
    }
    crate::skills::remove(tool)?;
    crate::launcher::unregister(tool)?;
    let _held = VERSIONS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    crate::source::discard_home(&home(tool), keep_source)?;
    let mut all = user_versions();
    all.retain(|(n, _)| n != tool.name);
    fs::write(root().join(VERSIONS_FILE), write_versions(&all)).map_err(|e| e.to_string())
}

pub fn reveal(path: &Path) -> Result<(), String> {
    let dir = if path.is_dir() { path } else { path.parent().ok_or("no folder")? };
    let opener = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(opener).arg(dir).spawn().map(|_| ()).map_err(|e| e.to_string())
}

pub fn place_self(target: Target, file: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = fs::canonicalize(&exe).unwrap_or(exe);
    let dest = if crate::image::seeded(&exe) {
        let dest = home(&crate::catalog::SUITE).join(target.exe(crate::catalog::SUITE.bin));
        fs::create_dir_all(home(&crate::catalog::SUITE)).map_err(|e| e.to_string())?;
        dest
    } else {
        exe
    };
    place_suite(target, file, &dest)
}

fn place_suite(target: Target, file: &Path, dest: &Path) -> Result<(), String> {
    let staging = std::env::temp_dir().join(format!("bench-suite-self-{}", std::process::id()));
    let _ = fs::remove_dir_all(&staging);
    let placed = unpack(file, &staging).and_then(|()| {
        let exe = target.exe(crate::catalog::SUITE.bin);
        let new =
            find_file(&staging, &exe).ok_or_else(|| format!("{exe} is not in the release"))?;
        replace(&new, dest)
    });
    let _ = fs::remove_dir_all(&staging);
    placed
}

pub fn sweep_self() {
    let Ok(exe) = std::env::current_exe() else { return };
    let exe = fs::canonicalize(&exe).unwrap_or(exe);
    let (Some(dir), Some(name)) = (exe.parent(), exe.file_name()) else { return };
    let name = name.to_string_lossy();
    let _ = fs::remove_file(dir.join(format!("{name}.old")));
    let _ = fs::remove_file(dir.join(format!(".{name}.new")));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::TOOLS;
    use egui_bench::update::{download, latest, probe_version};

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect()
    }

    fn scratch(label: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("bench-install-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn put_exe(dir: &Path, bin: &str) -> PathBuf {
        fs::create_dir_all(dir).unwrap();
        let exe = dir.join(format!("{bin}{}", std::env::consts::EXE_SUFFIX));
        fs::write(&exe, "bin").unwrap();
        exe
    }

    #[test]
    fn the_users_versions_win_over_the_seed_and_the_seed_fills_the_rest() {
        let seed = pairs(&[("gcad", "0.9.0"), ("calcbench", "0.1.0"), ("ngrind", "0.2.0")]);
        let user = pairs(&[("gcad", "0.9.4"), ("cycler", "0.2.2")]);
        let mut got = merge(&seed, &user);
        got.sort();
        assert_eq!(
            got,
            pairs(&[
                ("calcbench", "0.1.0"),
                ("cycler", "0.2.2"),
                ("gcad", "0.9.4"),
                ("ngrind", "0.2.0")
            ])
        );
        assert_eq!(merge(&seed, &[]), seed);
        assert_eq!(merge(&[], &user), user);
    }

    #[test]
    fn the_seed_versions_file_is_read_beside_the_seeded_tools() {
        let seed = scratch("seed-versions");
        fs::write(seed.join(VERSIONS_FILE), "gcad 0.9.0\ncalcbench 0.1.0\n").unwrap();
        assert_eq!(versions_in(&seed), pairs(&[("gcad", "0.9.0"), ("calcbench", "0.1.0")]));
        assert!(versions_in(&seed.join("missing")).is_empty());
        fs::remove_dir_all(&seed).unwrap();
    }

    #[test]
    fn a_tool_in_the_users_folder_wins_over_the_seeded_copy() {
        let tool = TOOLS.iter().find(|t| t.name == "gcad").unwrap();
        let base = scratch("precedence");
        let user = base.join("user");
        let seed = base.join("seed");
        assert_eq!(portable_in(&user, Some(&seed), tool), None);
        let seeded = put_exe(&seed.join(tool.name), tool.bin);
        assert_eq!(portable_in(&user, Some(&seed), tool), Some(seeded.clone()));
        assert_eq!(portable_in(&user, None, tool), None);
        let updated = put_exe(&user.join(tool.name), tool.bin);
        assert_eq!(portable_in(&user, Some(&seed), tool), Some(updated.clone()));
        fs::remove_dir_all(user.join(tool.name)).unwrap();
        assert_eq!(portable_in(&user, Some(&seed), tool), Some(seeded));
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    #[ignore = "downloads the suite's latest release"]
    fn the_suite_replaces_itself_from_its_latest_release() {
        let target = Target::host().unwrap();
        let release = latest(crate::catalog::SUITE.repo, None).unwrap();
        let package = crate::catalog::SUITE.package(target, &release.tag).unwrap();
        let asset = release.asset(&package.name).unwrap();
        let scratch = std::env::temp_dir().join("bench-suite-test-self");
        let file = download(asset, &scratch, |_, _| {}).unwrap();
        let dest = scratch.join("installed").join(target.exe("bench-suite"));
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::write(&dest, "old launcher").unwrap();
        place_suite(target, &file, &dest).unwrap();
        assert!(fs::metadata(&dest).unwrap().len() > 1_000_000);
        let left: Vec<_> = fs::read_dir(dest.parent().unwrap())
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(left.len(), 1);
        fs::remove_dir_all(&scratch).unwrap();
    }

    #[test]
    #[ignore = "downloads gcad and agentee and writes their skills under HOME"]
    fn agent_tools_install_their_skill_from_their_latest_release() {
        let target = Target::host().unwrap();
        for tool in TOOLS.iter().filter(|t| t.skill.is_some()) {
            let release = latest(tool.repo, Some(&cache())).unwrap();
            let package = tool.package(target, &release.tag).unwrap();
            let asset = release.asset(&package.name).unwrap();
            let scratch = std::env::temp_dir().join(format!("bench-suite-skill-{}", tool.name));
            let file = download(asset, &scratch, |_, _| {}).unwrap();
            place(tool, target, &package, &release.version, &file).unwrap();
            let _ = fs::remove_dir_all(&scratch);
            let placed = crate::skills::placed(tool);
            assert!(!placed.is_empty(), "{}", tool.name);
            for p in &placed {
                assert!(p.path.join("SKILL.md").is_file(), "{}", p.path.display());
            }
            assert!(crate::skills::current(tool, &release.version), "{}", tool.name);
            remove(tool, false).unwrap();
            assert!(
                crate::skills::placed(tool).iter().all(|p| p.how == crate::skills::How::Theirs)
            );
        }
    }

    #[test]
    #[ignore = "installs the tool named in BENCH_TOOL the way the launcher does"]
    fn the_named_tool_installs_the_way_the_launcher_does() {
        crate::log::install_for_test();
        crate::log::watch_secrets(&["GITHUB_TOKEN", "GH_TOKEN"]);
        let target = Target::host().unwrap();
        let name = std::env::var("BENCH_TOOL").unwrap();
        let tool = TOOLS.iter().find(|t| t.name == name).unwrap();
        let mut span = crate::log::Span::start(&format!("check {}", tool.name));
        let release = latest(tool.repo, Some(&cache())).unwrap();
        let (package, asset) = tool
            .packages(target, &release.tag)
            .into_iter()
            .find_map(|p| release.asset(&p.name).cloned().map(|a| (p, a)))
            .expect("no build for this machine");
        span.done();
        println!("{} {} via {}", tool.name, release.version, package.name);
        let scratch = std::env::temp_dir().join(format!("bench-suite-test-{}", tool.name));
        let started = Instant::now();
        let file = download(&asset, &scratch, |_, _| {}).unwrap();
        log::info!("downloaded {} in {:?}", asset.name, started.elapsed());
        place(tool, target, &package, &release.version, &file).unwrap();
        let warning = keep_source(tool, &release);
        println!("source warning: {warning:?}");
        let _ = fs::remove_dir_all(&scratch);
        println!("exe: {:?}", installed(tool).or_else(|| portable(tool)));
        println!("home: {}", home(tool).display());
        println!("log: {}", crate::log::path().display());
        let written = crate::log::written_bytes();
        println!("log bytes this run: {written}");
        if written > 0 {
            let derived = written * crate::log::keep_default() as u64;
            println!(
                "derived rotation size for {written} bytes over {} runs: {derived}",
                crate::log::keep_default()
            );
        }
        for line in crate::log::tail(400) {
            for name in ["GITHUB_TOKEN", "GH_TOKEN"] {
                if let Ok(token) = std::env::var(name)
                    && !token.is_empty()
                {
                    assert!(!line.contains(&token), "the {name} leaked into the log: {line}");
                }
            }
        }
    }

    #[test]
    #[ignore = "downloads every tool's latest release"]
    fn every_tool_installs_from_its_latest_release() {
        let target = Target::host().unwrap();
        for tool in &TOOLS {
            let release = latest(tool.repo, Some(&cache())).unwrap();
            let package = tool.package(target, &release.tag).unwrap();
            let asset = release.asset(&package.name).unwrap();
            let scratch = std::env::temp_dir().join(format!("bench-suite-test-{}", tool.name));
            let file = download(asset, &scratch, |_, _| {}).unwrap();
            place(tool, target, &package, &release.version, &file).unwrap();
            let _ = fs::remove_dir_all(&scratch);
            let exe = crate::catalog::locate(&[home(tool)], tool.bin).unwrap();
            if tool.version_flag {
                assert_eq!(probe_version(&exe), Some(release.version.clone()), "{}", tool.name);
            }
            assert!(versions().contains(&(tool.name.to_string(), release.version)));
        }
    }
}
