# bench suite

A launcher for the bench tools. It installs each one from that tool's own GitHub
releases, keeps it up to date, and starts it.

| tool | what it does |
|---|---|
| [gcad](https://github.com/v0l/gcad) | Parametric CAD written like G-code, one operation per line |
| [agentee](https://github.com/v0l/agentee) | Boards, schematics, layouts and simulations as plain TOML |
| [printfarm](https://github.com/v0l/printfarm) | Every 3D printer in one window: state, temperatures, camera, job queue and history |
| [Antenna Toolbox](https://github.com/v0l/antenna-toolbox) | Antenna modelling, NanoVNA control and radio path planning |
| [WaveShark](https://github.com/v0l/waveshark) | Wireshark for the radio spectrum |
| [radio_tool](https://github.com/v0l/radio_tool) | Firmware and codeplugs for TYT, Baofeng, Radioddity, Yaesu and Ailunce radios |
| [thermview](https://github.com/v0l/thermview) | Radiometric thermal images from InfiRay, Hikmicro, DJI and FLIR |
| [Cycler](https://github.com/v0l/cycler) | Cell-level battery cycle testing |
| [Testbench](https://github.com/v0l/testbench) | Bench supply, electronic load, NanoVNA and USB oscilloscope in one window |
| [Battery Control](https://github.com/v0l/battery-control) | Monitor and control BMSes and power stations over Bluetooth or serial |
| [agentbench](https://github.com/v0l/agentbench) | Coding agents in your git projects, with an issue tracker beside them |
| [coldbench](https://github.com/v0l/coldbench) | Bitcoin wallet for Jade, Coldcard and Trezor, laid out like Sparrow |
| [ngrind](https://github.com/v0l/ngrind) | Vanity npubs and NIP-13 proof of work on the GPU or CPU |
| [Inference Bench](https://github.com/v0l/inference-bench) | A local LLM server with its own specrt engine, config-driven JIT kernels and auto-updating model support, built to replace vLLM |
| [calcbench](https://github.com/v0l/calcbench) | Units, constants and a formula solver for electronics, physics and maths, with a calculator |
| [cambench](https://github.com/v0l/cambench) | CAM toolpaths from a text file: G-code for grbl, LinuxCNC, Marlin lasers and Fanuc, checked by simulation |
| [mailbench](https://github.com/v0l/mailbench) | An encrypted, keyboard first mail client with a command line and an agent skill |
| [inverterbench](https://github.com/v0l/inverterbench) | Reads Victron VE.Bus inverters and chargers and VE.Direct solar chargers and battery monitors, read only |

Every tool keeps its own repo, version and release. The suite only reads them.

## Install

Download `bench-suite` for your machine from
[releases](https://github.com/v0l/bench-suite/releases), or on Linux and macOS:

```sh
curl -fsSL https://benchsuite.net/install.sh | sh
```

On Debian and Raspberry Pi OS add the [v0l apt repository](https://apt.v0l.io) and run `sudo apt install bench-suite`. The per tool package names and the AUR names are in [docs/packaging.md](docs/packaging.md).

The suite installs every tool from its own manifest and keeps that route, even for a tool that is also an apt or AUR package: the launcher's copy sits beside the tool's source tarball, and an apt or AUR copy does not.

## What it does

On start it asks GitHub for the latest release of every tool and of itself.
A tool that is missing gets an install button, one that is behind gets an
update button, and the launcher offers to replace itself when a new one is out.
Downloads are checked against the sha256 GitHub publishes for them.

Tools are installed with the platform's own installer, the same as if you had downloaded it:
the `.msi` on Windows, the `.dmg` on macOS (into `/Applications`, or `~/Applications`), and the
`.deb` or `.rpm` on Linux, run through `apt-get`, `dnf`, `zypper`, `dpkg` or `rpm` with `pkexec`
asking for your password. They appear in Start search, Spotlight and the application menu, and
keep working if the suite is removed. Uninstall runs the matching uninstall.

A tool that publishes no installer for your machine (and any Linux machine without `pkexec` or a
package manager) is unpacked into the suite's data folder instead
(`~/.local/share/bench-suite/tools`, `~/Library/Application Support/bench-suite/tools` or
`%LOCALAPPDATA%\bench-suite\tools`) and given a desktop entry or Start Menu shortcut. A tool you
installed some other way, beside the launcher, in a folder listed in `BENCH_SUITE_TOOLS` or on
`PATH`, is found and launched too, and its version is read with `--version` where the tool has one.

## System tab

The System tab shows this machine in plain words: the CPU (model, cores and threads, clock,
the instruction sets the tools care about, load), RAM (with swap and ZRAM), each network
interface (state, address, link speed, Wi-Fi network and signal) and each disk (model, size,
bus, where it is mounted). On the USB image a key under Disks opens the Disks tab to mount one.

The GPU card lists each device the way the GPU tools will see it, not the way the OS lists it.
It asks the same libraries the tools load, the same way inference-bench does in
`specrt::hardware::probe_idle` (`crates/specrt/src/hardware.rs` in v0l/inference-bench): `libcuda`
through cudarc for NVIDIA cards, with the CUDA driver and NVRTC versions, and wgpu for the rest
(backend, driver, largest buffer, subgroup size, cooperative matrix support). An NVIDIA card
that CUDA drives is not listed a second time under Vulkan, and OpenGL adapters are left out because
the tools' wgpu does not use them. Each device says what the apps will
use, `CUDA` or `wgpu (Vulkan)`, or why there is no usable GPU, including the image's safe graphics
entry (`bench.graphics=safe`), which keeps the NVIDIA driver off.

"Copy as text" puts the whole report on the clipboard for a bug report, and
`bench-suite --system-report` prints the same report without opening a window. The tab reads the
system every 3 seconds only while it is open. The parsers are tested against files recorded from
real machines in `tests/fixtures/machine` (`capture.sh` on Linux, `record-remote.sh` for macOS and
Windows over ssh). `usb/system-check.sh IMAGE OUTDIR` boots the USB image in QEMU with the default
and the safe graphics entries and screendumps the tab (run it in the `debian:trixie` container that
builds the image, it needs mtools); the dumps from 1 Dec are in `docs/design/usb-image/system-*.png`.

## Agent chat

The Agent key in the header turns the window into a coding agent. Under Model it takes the
address of any server speaking the OpenAI chat completions API with tool calls (OpenAI,
OpenRouter, llama.cpp, vLLM, Ollama), the model to ask for, a key where the server wants one,
and a workspace folder (`~/Documents/bench-suite` by default).

The agent loads a tool's skill, writes the tool's files in the workspace, and runs the tool's
headless command line to check them, then opens the result in the tool's own window. It reads
the skills in `~/.agents/skills` and in the workspace's `.agents/skills`. File tools stay inside
the workspace. `run_tool` only runs the subcommands listed for each tool in `src/catalog.rs`,
with paths inside the workspace. `bash` runs shell commands in an OS sandbox (Landlock on Linux,
Seatbelt on macOS): the system and the tools are readable, only the workspace is writable, the
rest of your files are hidden from it and the network is open. Windows has no sandbox yet, so
`bash` is not offered there. When the work needs a folder outside the workspace the agent calls `request_access` and you
choose read only, read and write, or no; the sandbox and the file tools then reach exactly that
folder and nothing around it. `run_tool` takes a shared folder's path only if it was shared for
writing. It can also install, update, start and (after you confirm)
uninstall tools.

Settings are kept in `bench-suite/agent` in your config folder, readable by you only.

## Agent skills

gcad and agentee are made to be driven by a coding agent, and each release ships
the skill that teaches one how. Installing or updating either puts its skill in
`~/.agents/skills/<tool>`, which Codex, Cursor, OpenCode, Gemini CLI, GitHub
Copilot, pi and most other agents read, the same layout `npx skills add -g`
uses. Claude Code, Windsurf, Goose, Roo Code, Kiro and Qwen Code read their own
folders, so where one of those is set up the suite links its skills folder to
that copy. A skill you put there yourself is left alone, and uninstalling a
tool removes only the copy and links the suite made.

Drop a file on the window and it opens in the tool that reads it: a `.gcad` in
gcad, a `.pcb.toml` or a project folder in agentee, a radiometric `.jpg` in
thermview, a `.gcode` in printfarm.

GitHub answers 60 unauthenticated checks an hour. The last answer for each tool
is kept and asked about again with its ETag, which does not count against that,
and `GITHUB_TOKEN` or `GH_TOKEN` is used when set.

## Logging

Every install, update, download, verify, launch and removal step is written to
one rotating log in the data folder (`bench-suite.log`). It carries the startup
block (version, platform, install root and log path), a duration for every
step, and a panic with its location. Tokens from `GITHUB_TOKEN`, `GH_TOKEN` and
the agent key are replaced before anything is written. Each file holds
`log.max_bytes` and a number of them are kept (`log.keep`, set in the settings
screen or with `config set`). The default kept count is the number of installs
one full update round makes in a session: 19 on 17 Dec 2026, one per tool of the
catalog, so the log covers the last full round. The slider keeps it adjustable
from 1, the current run. The default size is the larger of the bytes the last
run wrote (`log.run_bytes`) and the largest measured install, times the kept
count, with the startup block as the floor so a run is never split. Measured on
17 Dec 2026 at debug level, one install per tool under an empty HOME, all 19
tools: smallest 5845 bytes (ngrind), largest 8495 bytes (inference-bench);
agentee 5852, gcad 8226, calcbench 8431, cambench 8397, coldbench 8412. The log always holds about that many runs, measured on this machine, at
whatever level it runs.

The level is `info` by default. Set it with `BENCH_SUITE_LOG=debug`, with
`bench-suite log level debug`, or from the settings window. Read it with
`bench-suite log tail 200`, `bench-suite log path`, `bench-suite log export
OUT` or `bench-suite log-export FOLDER` for a bug report bundle. The GUI keeps
its settings in its own store; `config.toml` beside the log is the one time
seed and the headless `config` commands' file:

```
bench-suite config list
bench-suite config get source.keep
bench-suite config set log.level debug
bench-suite config export settings.toml
bench-suite config import settings.toml
```

`BENCH_SUITE_ROOT` puts every file the suite writes under one folder, which is
how the tests and an agent try an install without touching the real one.

The logging stack is the standard `log` facade with `log4rs` for the file, and
only what no library gives is written here: the redaction, the startup block,
the panic hook and the step spans. The candidates compared:

| library | licence | last release | platforms | build cost |
|---|---|---|---|---|
| log4rs (picked) | MIT OR Apache-2.0 | 1.4.0, Sep 2025 | Linux, macOS, Windows | pulls chrono, serde_yaml and typemap; about 30 crates |
| tracing-appender | MIT | 0.2.6, Dec 2026 | Linux, macOS, Windows | needs the tracing stack, not the `log` facade the suite uses |
| fern | MIT | 0.7.1, Dec 2024 | any Rust target | no rotation at all, so a home made one would be needed |

log4rs was picked because it is the only one that does rotation by size with a
kept count itself, works with the `log` facade and runs on all three desktop
platforms the suite ships to. Its cost is the extra dependency tree, accepted
for not writing rotation by hand.

## Adding a tool

Add an entry to `TOOLS` in `src/catalog.rs`: its repo, binary, the arguments
that open a file, and the name of its release asset for each platform. Its
icon goes in `assets/icons/<name>.svg`, drawn on the same 64 px tile as the
others.

## Release

Move the `Unreleased` entries in `CHANGELOG.md` under the new version, then
tag `v*`. CI builds the launcher for each platform and publishes
`bench-suite-<target>.tar.gz` (`.zip` on Windows), the asset names the
launcher looks for when it updates itself, with that version's changelog
section as the release notes. A tag with no section fails the release.

Every tool in the suite keeps a `CHANGELOG.md` the same way, and the
launcher's "Release notes" link opens the GitHub release built from it.

## Licence

GPL-3.0-or-later. Copyright © 2026 Kieran Harkin. You may share and change it under the terms of
the GNU General Public License, version 3 or any later version; see [LICENSE](LICENSE). Releases
before 0.7.0 were published under MIT and stay available under it.
