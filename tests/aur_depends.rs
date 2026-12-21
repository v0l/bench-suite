const REQUIRED: [&str; 15] = [
    "dbus",
    "gcc-libs",
    "glibc",
    "libglvnd",
    "libx11",
    "libxcb",
    "libxcursor",
    "libxi",
    "libxkbcommon",
    "libxkbcommon-x11",
    "libxrandr",
    "mesa",
    "systemd-libs",
    "vulkan-icd-loader",
    "wayland",
];

#[test]
fn aur_depends_lists_every_library_the_binary_loads_at_run_time() {
    let pkgbuild = include_str!("../packaging/aur/PKGBUILD.in");
    let line = pkgbuild
        .lines()
        .find(|l| l.starts_with("depends=("))
        .expect("depends line");
    let missing: Vec<&str> = REQUIRED
        .iter()
        .copied()
        .filter(|name| !line.contains(&format!("'{name}'")))
        .collect();
    assert!(missing.is_empty(), "depends lacks {missing:?}");
}
