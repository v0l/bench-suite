## [Unreleased]

### Added
- Every install, update, download, verify, launch and removal step is logged with its duration to
  a rotating file (`bench-suite log path|tail|export|level`), with a startup block, a panic hook
  and token redaction. The file part is log4rs on the standard `log` facade.
- Headless commands for the launcher's own settings and log: `bench-suite config list|get|set`
  and `bench-suite log-export FOLDER`. `BENCH_SUITE_ROOT` moves every file the suite writes under
  one folder. The agent can read the log and change the settings with `log_tail`, `log_path`,
  `settings` and `set_setting`.

## [0.10.1] - 2026-12-03

### Added
- The System tab can make a bootable USB stick on installs that are not the bench image: it
  downloads the release image, lists only removable drives, asks you to type the drive to confirm,
  writes it and reports verified only after reading the stick back. Written and read back on a
  Linux loop device, a macOS disk image and a Windows VHD.
- New in the catalog: mailbench, inverterbench and vehiclebench, with icons, guides and the
  mailbench agent skill. They are in the USB image too.

### Fixed
- The USB image release no longer needs `column` to pin the tool list.
- The Ubuntu CI job finds the software Vulkan driver under either file name.
- The release workflow has a `dry_run` input that builds every job, the USB image included, and
  publishes nothing.

## [0.10.0] - 2026-12-01

### Added
- A bootable USB image for x86-64 PCs: the launcher plus every tool on one stick, seeded releases
  with their source tarballs and agent skills, a persistent data partition, and a "Safe graphics"
  boot entry for NVIDIA cards. The launcher shows a notice when a newer stick image exists. It
  boots UEFI only, and the release ships it as `bench-suite-usb-<tag>.img.zst` with its sha256.
- A Disks page for the image: partitions and filesystems through udisks2, mount and unmount with a
  polkit rule and a `bench-disks` service, and writes stay disabled on a disk that was not closed
  cleanly until it is unmounted again. `bench-disks` is a command line for the same on any Linux.
- A System tab: CPU, memory, network and disks on Linux, macOS and Windows, GPU adapters and CUDA
  devices with a verdict for each, and `bench-suite --system-report` to print it in the terminal.
- Secure Boot on the image: the boot chain and NVIDIA modules are signed, the launcher enrolls the
  key from the EFI partition and shows the enrol steps, and the release notes print the key
  fingerprint.
- Windows is built from a matrix job and the installer is tested on a Windows runner, and a `.msi`
  is published for the suite itself.

### Changed
- The image desktop is labwc with a taskbar instead of sway.
- GPU adapters report Vulkan, Metal and DX12 only; OpenGL adapters are left out because they cannot
  drive the apps, and the CUDA card is not listed a second time under Vulkan.
- A disk unmounted from the Disks page stays unmounted until it is unplugged and plugged back in.

### Fixed
- Screen readers and tests find labels on the header and the update banner.
- The phone layout stacks the header and fits the System tab and the Disks page.

## [0.9.1] - 2026-11-14

### Added
- Inference Bench in the catalog.
- Calcbench in the catalog.
- cambench in the catalog.
- Every install and update keeps the source tarball of that release in `source/` beside the tool, with a `SHA256SUMS`. Each tool page has a source section to open the extracted source, vendor its dependencies for offline builds, and download it again. Settings can turn this off and shows the disk used. Uninstalling asks whether to keep the source.
- The agent has a `source` tool that unpacks a tool's source and says how to build it.
- The release workflow uploads `bench-suite-<tag>-source.tar.gz` with its sha256.
- The agent now comes from the agentbench crates, and egui_bench is 0.10.0.

### Fixed
- The dismiss button on the notification no longer wraps its text onto several lines.

## [0.8.5] - 2026-11-01

### Fixed
- Copy and paste work again and links open in the browser, which the egui 0.37 bump had broken. The window renders with wgpu instead of glow.

## [0.8.4] - 2026-10-31

### Changed
- vsync is on again. The hang on a hidden workspace is fixed in egui 0.37, so the workaround is gone.

## [0.8.3] - 2026-10-31

### Fixed
- Choice boxes and text fields have accessible names, for screen readers and UI tests.

## [0.8.2] - 2026-10-30

### Changed
- egui and eframe 0.37, which keeps the window running on Wayland when its workspace is hidden.

## [0.8.1] - 2026-10-30

### Fixed
- Installing a tool no longer hangs forever when no polkit authentication agent is running. It stops at once and prints the `sudo` command to run instead.
- The window no longer shows "not responding" when it is on another workspace: vsync is off, so a hidden window is never blocked waiting for a frame.

## [0.8.0] - 2026-10-30

### Added
- Testbench: a bench supply, electronic load, NanoVNA and USB oscilloscope in one window.

### Changed
- Tools are now installed with the platform's own installer, as if you had opened it yourself: the `.msi` on Windows (through `msiexec`), the `.dmg` on macOS (the app goes into `/Applications`, or `~/Applications` if that is not writable), and the `.deb` or `.rpm` on Linux (through `apt-get`, `dnf`, `zypper`, `dpkg` or `rpm`, with `pkexec` asking for permission). They show up in Start search, Spotlight and the application menu, and no longer depend on the suite. Uninstalling runs the matching uninstall.
- Tools that publish no installer for the machine (agentee and coldbench, and any Linux machine without `pkexec` or a package manager) are still unpacked into the suite's folder, now with a desktop entry on Linux or a Start Menu shortcut on Windows.
- A tool installed earlier into the suite's folder is replaced by the proper install the next time it is installed or updated.

## [0.7.2] - 2026-10-23

### Changed
- agentbench installs from its renamed repo, `v0l/agentbench`.

## [0.7.1] - 2026-10-23

### Changed
- foreman is now agentbench, with its new name on the card, in the README and in the release files the suite looks for (`agentbench-<tag>-<target>`). It still installs from `v0l/foreman` until that repo is renamed, and it only installs from a release made under the new name.
- Built on egui_bench 0.5.5. Web addresses typed as plain text in a README or changelog are now links, and inline code, list numbers and bullets sit on the same baseline as the text beside them.

## [0.7.0] - 2026-10-23

### Added
- ngrind, a miner for vanity npubs and NIP-13 proof of work on the GPU or CPU. The agent can list its devices and is told how to run the rest.

### Changed
- Two new groups: development, which now holds foreman, and keys, which holds coldbench and ngrind.

## [0.6.0] - 2026-10-23

### Added
- coldbench, a watch-only Bitcoin wallet for Jade, Coldcard and Trezor laid out like Sparrow, with Stonewall privacy spends. Its card says when it has no release to install yet. A `.psbt` dropped on the suite opens in it.

## [0.5.1] - 2026-10-23

### Changed
- foreman has its own icon, a face in a hard hat.

## [0.5.0] - 2026-10-23

### Added
- foreman, coding agents in git worktrees with an issue tracker, installs and updates from the suite.

## [0.4.3] - 2026-10-19

### Fixed
- On macOS the agent's shell could not resolve names or run a compiler, so downloads, git and builds failed.

### Changed
- radio_tool opens its window, and a `.rdt` codeplug dropped on the suite opens in it.

## [0.4.2] - 2026-10-19

### Added
- A page for every tool, opened by clicking its card: what it can do, a screenshot from its README, what it opens, what the coding agent can run on it, and its README and changelog.
- radio_tool, firmware and codeplugs for TYT, Baofeng, Radioddity, Yaesu and Ailunce radios. The agent can run its file commands and open its window.

## [0.4.1] - 2026-10-19

### Added
- A README and changelog reader for every tool and the suite, in the card menu and from "what is new" on the update banner, with a key to open the page in a browser.

## [0.4.0] - 2026-10-19

### Added
- Battery Control, a live monitor and control window for BMSes and power stations.
- A coding agent that fills the window, opened with the Agent key in the header. It talks to any
  OpenAI-compatible server (set under Model) and renders its replies as markdown, with code
  blocks you can copy, tables, lists and links.
- It loads the agent skills of the installed tools (`load_skill`), reads and writes files in a
  workspace folder, and runs each tool's headless command line (`gcad check`, `agentee edit`,
  `thermview render` and the like) to check its own work. It cannot leave the workspace, run
  anything but the listed subcommands, or start a tool's window except through `launch`.
- A `bash` tool runs shell commands in an OS sandbox (Landlock on Linux, Seatbelt on macOS, through
  the `nono` crate): it reads the system and the installed tools, writes only inside the workspace,
  and cannot read the rest of your files. The network is open. Not available on Windows.
- `request_access` asks you to share a folder outside the workspace, with a reason, and you choose
  read only, read and write, or no. The file tools and `bash` can then use it until you click it
  away or clear the chat. Credential folders and the whole home folder are refused without asking,
  and the tab reads "agent needs you" while a request waits.
- It can also list the tools, check for updates, install or update one, start one on a file, and
  ask you to confirm an uninstall. It is told what each tool does and which files it opens.

### Fixed
- Restarting after an update opened nothing and said file not found, because the running program
  was looked up by the name the update had just moved it to.

## [0.3.0] - 2026-10-18

### Added
- printfarm, every 3D printer in one window. A `.gcode` dropped on the launcher is queued in it.

## [0.2.0] - 2026-10-14

### Added
- Installing or updating gcad or agentee installs the agent skill its release ships, in
  `~/.agents/skills` where Codex, Cursor, OpenCode, Gemini CLI, GitHub Copilot and pi read it,
  linked for Claude Code, Windsurf, Goose, Roo Code, Kiro and Qwen Code where they are set up.
  A skill you put there yourself is left alone, and uninstalling removes only what the suite
  made. The card says where the skill went.

## [0.1.1] - 2026-10-13

### Added
- Windows `.msi` and macOS `.dmg` installers, with the suite's icon.
- agentee opens on a project folder you pick.
- A tool that exits with an error shows the last line it wrote.

### Fixed
- The layout in a narrow window.

## [0.1.0] - 2026-10-13

First release.

### Added
- One window for gcad, agentee, Antenna Toolbox, WaveShark, thermview and Cycler: install,
  update, launch and uninstall each from its own GitHub releases, checked against the sha256
  published with them.
- Updates itself when a new launcher is out.
- Finds a tool installed some other way, beside the launcher, in `BENCH_SUITE_TOOLS` or on
  `PATH`, and reads its version.
- Drop a file on the window to open it in the tool that reads it, with recent files per tool.
- Release checks cached with ETags so they do not run into GitHub's limit, and `GITHUB_TOKEN`
  or `GH_TOKEN` used when set.

[Unreleased]: https://github.com/v0l/bench-suite/compare/v0.10.1...HEAD
[0.10.1]: https://github.com/v0l/bench-suite/compare/v0.10.0...v0.10.1
[0.10.0]: https://github.com/v0l/bench-suite/compare/v0.9.1...v0.10.0
[0.9.1]: https://github.com/v0l/bench-suite/compare/v0.8.5...v0.9.1
[0.8.5]: https://github.com/v0l/bench-suite/compare/v0.8.4...v0.8.5
[0.8.4]: https://github.com/v0l/bench-suite/compare/v0.8.3...v0.8.4
[0.8.3]: https://github.com/v0l/bench-suite/compare/v0.8.2...v0.8.3
[0.8.2]: https://github.com/v0l/bench-suite/compare/v0.8.1...v0.8.2
[0.8.1]: https://github.com/v0l/bench-suite/compare/v0.8.0...v0.8.1
[0.8.0]: https://github.com/v0l/bench-suite/compare/v0.7.2...v0.8.0
[0.7.2]: https://github.com/v0l/bench-suite/compare/v0.7.1...v0.7.2
[0.7.1]: https://github.com/v0l/bench-suite/compare/v0.7.0...v0.7.1
[0.7.0]: https://github.com/v0l/bench-suite/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/v0l/bench-suite/compare/v0.5.1...v0.6.0
[0.5.1]: https://github.com/v0l/bench-suite/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/v0l/bench-suite/compare/v0.4.3...v0.5.0
[0.4.3]: https://github.com/v0l/bench-suite/compare/v0.4.2...v0.4.3
[0.4.2]: https://github.com/v0l/bench-suite/compare/v0.4.1...v0.4.2
[0.4.1]: https://github.com/v0l/bench-suite/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/v0l/bench-suite/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/v0l/bench-suite/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/v0l/bench-suite/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/v0l/bench-suite/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/v0l/bench-suite/releases/tag/v0.1.0
