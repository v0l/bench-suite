# Bootable USB image (plan)

The plan behind #1648: a USB stick image that boots any x86-64 PC straight into the bench-suite launcher, with every bench tool installed and its source tarball beside it, so it works with no network and no install. Settings and work persist on the stick. arm64 is a later question.

This is slice 0, the plan. Sizes come from the real release assets (`gh release view --json assets`, 30 Nov 2026), from the copies the launcher installed on this desktop, and from Debian 13 package metadata (`apt-cache show`, installed size and `.deb` size). Slice 1 has since built the image: its measured sizes and boot time are in section 10.

## 1. What is on the stick

Every tool in `src/catalog.rs` `TOOLS`, plus the launcher itself. Each is unpacked from its Linux x86-64 `tar.gz` the way `install::place_portable` does it today (the folder holding the binary is copied whole, so `skills/`, `docs/`, `README.md` and `LICENSE` come along), and its source is kept as `source/<name>-<tag>.tar.gz` with `SHA256SUMS` and the `.from` marker, exactly as `src/source.rs` `fetch` writes it. The `.tar.gz` is used, not the `.deb`, because the launcher's own install path and its update path both use it, and because a `.deb` would put the tool under `/usr`, where `install::installed` would find it and an update in the user's folder would be shadowed.

| Tool | Tag | Linux x86-64 asset | Asset | Unpacked | Source on the stick | Source | CLI | Skill |
|---|---|---|---|---|---|---|---|---|
| gcad | v0.9.0 | `gcad-x86_64-unknown-linux-gnu.tar.gz` | 25.2 MB | 74 MB | `gcad-v0.9.0-source.tar.gz` (release) | 20.9 MB | `gcad` | `gcad` |
| cambench | none | **no release yet** | 0 | 0 | tag archive once tagged; HEAD is 0.08 MB | 0.08 MB | `cambench` | `cambench` |
| agentee | v0.5.0 | `agentee-x86_64-unknown-linux-gnu.tar.gz` | 24.0 MB | 74 MB | GitHub tag archive (no source asset) | 15.9 MB | `agentee` | `agentee` |
| printfarm | v0.2.3 | `printfarm-x86_64-unknown-linux-gnu.tar.gz` | 10.1 MB | 29 MB | release | 0.6 MB | none | none |
| antenna-toolbox | v0.2.3 | `antenna-toolbox-v0.2.3-x86_64-unknown-linux-gnu.tar.gz` | 11.5 MB | 35 MB | release | 0.6 MB | none | none |
| waveshark | v0.5.5 | `waveshark-0.5.5-linux-x86_64` (bare binary) | 131.8 MB | 132 MB | release | 5.0 MB | none | none |
| radio_tool | v0.6.0 | `radio_tool-x86_64-unknown-linux-gnu.tar.gz` | 15.8 MB | 33 MB | release | 0.7 MB | `radio_tool` | none |
| thermview | v0.1.4 | `thermview-x86_64-unknown-linux-gnu.tar.gz` | 7.9 MB | 24 MB | release | 1.0 MB | `thermview` | none |
| battery-control | v0.1.2 | `battery-control-x86_64-unknown-linux-gnu.tar.gz` | 8.6 MB | 18 MB | release | 0.5 MB | none | none |
| cycler | v0.2.2 | `cycler-v0.2.2-x86_64-unknown-linux-gnu.tar.gz` | 13.2 MB | 41 MB | release | 0.6 MB | `cycler` | none |
| testbench | v0.1.5 | `testbench-v0.1.5-x86_64-unknown-linux-gnu.tar.gz` | 9.3 MB | 22 MB | release | 0.2 MB | `testbench` | none |
| agentbench | v0.10.0 | `agentbench-v0.10.0-x86_64-unknown-linux-gnu.tar.gz` | 44.3 MB | about 120 MB | release | 2.4 MB | none | none |
| coldbench | v0.3.0 | `coldbench-x86_64-unknown-linux-gnu.tar.gz` | 14.0 MB | 39 MB | GitHub tag archive | 0.2 MB | none | none |
| inference-bench | v0.2.1 | `inference-bench-v0.2.1-x86_64-unknown-linux-gnu.tar.gz` | 43.6 MB | about 150 MB | release | **300.3 MB** | `inference-bench` | none |
| calcbench | v0.1.0 | `calcbench-v0.1.0-x86_64-unknown-linux-gnu.tar.gz` | 8.2 MB | 24 MB | release | 0.6 MB | `calcbench` | `calcbench` |
| ngrind | v0.2.0 | `ngrind-x86_64-unknown-linux-gnu.tar.gz` | 22.5 MB | 70 MB | GitHub tag archive | 0.4 MB | `ngrind` | none |
| bench-suite | v0.9.1 | `bench-suite-x86_64-unknown-linux-gnu.tar.gz` | 14.0 MB | 41 MB | release | 0.3 MB | none | none |
| **Total** | | | **404 MB** | **about 990 MB** | | **350 MB** | | |

"Unpacked" is the size of the copy the launcher installed on this desktop (one release older for most tools); agentbench and inference-bench are estimated from their binaries in `~/.cargo/bin`. Tag archive sizes are from `git archive` of the tag (agentee, ngrind) and from codeload (coldbench).

Notes:

- **cambench has no release at all**, so it has no Linux x86-64 asset. The image build skips it with a line in the build log until it is tagged. Every other tool has a Linux x86-64 `tar.gz`.
- agentee, coldbench and ngrind publish no `<name>-<tag>-source.tar.gz`, so the build falls back to the GitHub tag archive, as `source::choose` does, and marks it `archive`.
- inference-bench's source is 300 MB, 86% of all the source on the stick. It is kept anyway: vision g2 says every tool keeps its source.
- The CLIs listed are the `cli_bin` (or the main binary where `cli_bin` is empty and `cli` is not). The image puts a symlink for each in `/usr/local/bin`, so a terminal and an agent find them on `PATH`.
- The four skills (`gcad`, `cambench`, `agentee`, `calcbench`) are installed into `~/.agents/skills` by `skills::install` on first start, which lands them on the data partition.
- Runtime libraries the binaries ask for (from `readelf -d` of the installed copies): `libc`, `libm`, `libgcc_s` for all; `libstdc++` (gcad, inference-bench); `libudev` (printfarm, antenna-toolbox, cycler, testbench, coldbench); `libdbus-1` (radio_tool, battery-control, cycler, testbench); `libasound` (waveshark, agentbench); `libusb-1.0` (coldbench); `libz` (inference-bench). Vulkan, GL, Wayland, X11 and xkbcommon are opened at run time by wgpu and winit.

## 2. Graphics stack

The apps are egui on wgpu (Vulkan first, GL as the fallback; calcbench and ngrind also build glow) with eframe's `wayland` and `x11` features.

**Compositor: labwc, a stacking desktop.** Started by greetd's `initial_session` as user `bench` with `labwc --config-dir /etc/bench-suite/labwc`. It looks and behaves like the Windows or GNOME desktop most people already know, so the stick works with the mouse alone:

- Every window has a title bar with minimise, maximise and close buttons (`rc.xml`, `<titlebar><layout>icon:iconify,max,close</layout>`). Right clicking the title bar gives the usual window menu.
- A window rule maximises every normal window when it first opens (`<windowRule identifier="*" type="normal">`), and foot too, so tools still fill the screen as they did under sway, but they can be made smaller or dragged.
- Alt+Tab and Alt+Shift+Tab cycle windows with an on screen list of their titles. Alt+F4 and Super+Q close, Super+Enter opens a terminal, Super+D brings back the launcher.
- Right clicking the empty desktop opens a menu: Bench Suite, Terminal, Restart, Power off. Restart and Power off run `systemctl reboot` and `systemctl poweroff`, which logind allows for the user on the active seat through polkit, with no root and no sudo.
- The theme (`themerc-override`) uses the egui_bench palette: CHASSIS `#17191d` and PANEL `#21242a` title bars, VALUE `#d5dbe3` text, READOUT `#f5a63b` for highlights and the window switcher, FAULT `#e26d5a` for the close button. `swaybg` paints the desktop in CHASSIS.

**Taskbar: waybar.** Along the bottom (`/etc/bench-suite/waybar/`), 36 px high. On the left, a pinned **Bench Suite** button with the launcher icon, then one button per running tool with its icon and name from the tool's desktop entry (`wlr/taskbar`, through wlr foreign toplevel management, which labwc provides). Clicking a tool's button brings it to the front, middle click closes it, right click minimises it. On the right, the network state, a clock and a **Power** button with Restart and Power off. The Bench Suite button runs `/usr/lib/bench-suite/focus-launcher`, which focuses the launcher window with `wlrctl toplevel focus app_id:bench-suite` (that also restores it when minimised) and starts the launcher when it is not running. The launcher itself is left off the task list, so the pinned button is its only entry.

**Why sway was dropped.** Slices 1 to 4 ran sway as a tabbed kiosk. Trying the image in QEMU, the user found it unusable for anyone who does not know sway: no close buttons, no taskbar, no visible way to switch tools, and closing a tool was Super+Q, which nobody guesses. The tab strip did switch windows but did not look clickable. labwc fixes all of that with a small config and the same wlroots base, so nothing changes for the apps: same Wayland protocols, same Xwayland fallback, same Mesa.

- cage is smaller (76 KB) but shows one window: once a tool opens, there is no way back to the launcher without closing it. Rejected.
- sfwbar, the other taskbar the issue named, is not packaged in trixie. waybar is, its GTK CSS styles the bar in the launcher palette directly, and its `wlr/taskbar` module reads icons from the desktop entries the launcher already writes.
- labwc, waybar, wlrctl, swaybg and their libraries (GTK 3, gtkmm, the PipeWire and Pulse client libraries waybar links) replace sway and swaybg in the package list; section 12 has the size cost.
- Xwayland is included (2.5 MB) for anything that falls back to X11.

**Mesa (Debian 13, 25.0.7):** `mesa-vulkan-drivers` (radv for AMD, anv and hasvk for Intel, nvk for NVIDIA, lavapipe), `libgl1-mesa-dri` and `mesa-libgallium` (radeonsi, iris, crocus, i915, nouveau, llvmpipe, virtio_gpu), `libegl-mesa0`, `libgbm1`, `libvulkan1`. llvmpipe and lavapipe mean a PC with no supported GPU still gets a launcher, slowly. `libllvm19` (124 MB installed) is the price of radeonsi and llvmpipe; it stays.

**Firmware:** `firmware-amd-graphics`, `firmware-intel-graphics`, `firmware-nvidia-graphics` (nouveau's GSP and older blobs), from non-free-firmware, all redistributable unmodified.

**Fonts, keymaps, input:** `fonts-dejavu-core` (egui ships its own fonts, this covers terminals and portals), `fonts-noto-core` only if slice 4 finds a tool that needs more scripts (42 MB installed), `xkb-data` with the layout picked in the launcher's settings and written to labwc's `environment` file as `XKB_DEFAULT_LAYOUT`, `libinput` for touchpads and touch screens.

**NVIDIA laptops and desktops:** the default image carries NVIDIA's own stack as well (section 13, #1662): the open kernel modules, GSP firmware, CUDA, Vulkan, EGL and GLX user space and `nvidia-smi`. The default boot entry uses it; a "Safe graphics" entry boots nouveau with NVK instead, for cards the driver does not support (Maxwell, Pascal and Volta, which the open modules do not drive) and for anything the NVIDIA driver breaks. Optimus laptops render on the Intel or AMD iGPU and that is fine for these apps. Licence terms are the ones in inference-bench `docs/design/bare-metal.md` section 2.4: the open kernel modules are MIT/GPLv2; the GSP firmware and driver user space may be redistributed unmodified for a kernel under an OSI licence, with the NVIDIA Driver License text travelling with the image (section 1.1(d)); the GeForce in a datacentre clause (2.8) does not apply to a user's own PC.

## 3. Hardware the tools need

| Tool | Hardware | How it reaches it | Needs in the image |
|---|---|---|---|
| printfarm | Marlin printers over USB; SD cards; cameras by HTTP snapshot | serialport, libudev; `udisksctl` for SD cards (`src/removable.rs`) | `cdc_acm`, `ch341`, `ftdi_sio`, `cp210x`; tty uaccess rule; `udisks2` |
| antenna-toolbox | NanoVNA | serialport | `cdc_acm`; rule for 0483:5740 |
| waveshark | RTL-SDR, HackRF, Airspy, LimeSDR, GPS; audio out | its own USB drivers over nusb, `liblimesuite` dlopened, ALSA | rules for each SDR; blacklist `dvb_usb_rtl28xxu`; PipeWire with the ALSA plugin; `limesuite` optional |
| radio_tool | TYT, Baofeng, Radioddity, Yaesu, Ailunce radios over USB, cable or Bluetooth | nusb, serialport, btleplug | its rules; serial modules; bluez |
| thermview | thermal image files | files only today | none; `uvcvideo` is cheap if a live thermal camera (InfiRay P2 Pro is UVC) comes later |
| battery-control | BMSes and power stations over BLE or serial (RS485 adapters) | btleplug (bluez over dbus), tokio-serial | bluez, dbus, serial modules |
| cycler | BMSes and chargers | nusb, serialport, dbus | serial modules, CH340 (1a86:7523) |
| testbench | bench supplies, loads, NanoVNA, Hantek DSO5102P, Rigol, Siglent and Keysight over USBTMC | nusb, libudev, dbus | its Hantek rule; `usbtmc` rule; serial modules |
| agentbench | microphone and speaker for speech; network | cpal (ALSA), rfd over the XDG portal; runs `git` | PipeWire, `git`, `xdg-desktop-portal` with a file chooser backend, NetworkManager |
| coldbench | Jade (serial), Coldcard (hidraw), Trezor (libusb and hidraw) | serialport, hidapi, rusb | rules for each wallet |
| inference-bench, ngrind | GPU | wgpu, CUDA optional | section 2 |
| gcad, cambench, agentee, calcbench | none | | |

**Stack:** systemd-udevd, dbus, bluez (`bluetoothd` and `btusb`), NetworkManager with wpa_supplicant (nm-applet in the taskbar tray, `nmtui` in a terminal; section 16), rfkill, PipeWire with wireplumber, pipewire-pulse and pipewire-alsa (cpal and waveshark speak ALSA, the plugin routes them to PipeWire), polkit, udisks2. Firmware for Wi-Fi, Bluetooth and audio: `firmware-iwlwifi`, `firmware-realtek`, `firmware-atheros`, `firmware-mediatek`, `firmware-sof-signed` (modern Intel laptop audio), `firmware-misc-nonfree`.

**udev rules.** All use `TAG+="uaccess"`, so the user logged in on the seat gets the device with no group and no root.

| Rule | Source | Devices |
|---|---|---|
| `60-librtlsdr0.rules` | Debian `librtlsdr0` | RTL-SDR dongles |
| `60-libhackrf0.rules` | Debian `libhackrf0` | HackRF |
| `60-libairspy0.rules` | Debian `libairspy0` | Airspy |
| `64-limesuite.rules` | Debian `limesuite-udev` | LimeSDR |
| `99-radio-tool.rules` | radio_tool `rust/udev/` (ships it) | 0483:df11, 15a2:0073, 045b:0025 |
| `60-testbench-hantek.rules` | testbench `packaging/linux/` (ships it) | Hantek 049f:505a |
| `70-bench-serial.rules` | written for the image | every USB tty (`SUBSYSTEM=="tty", SUBSYSTEMS=="usb"`): FTDI, CH340, CP210x, PL2303, cdc_acm, NanoVNA 0483:5740, Jade |
| `70-bench-usbtmc.rules` | written for the image | `usbtmc*` (Rigol, Siglent, Keysight) |
| `70-bench-wallets.rules` | written for the image | Jade 10c4:ea60, 1a86:55d4, 303a:4001; Trezor 534c:0001, 1209:53c0, 1209:53c1 (usb and hidraw); Coldcard d13e:cc10 (hidraw) |
| `blacklist-rtl.conf` (modprobe) | written for the image | keeps `dvb_usb_rtl28xxu` off RTL-SDR dongles |

waveshark, coldbench, cycler, printfarm and battery-control ship no rules today; slice 3 files an issue in each to ship its own, so the image only collects them.

The serial ports need no group either: the uaccess tag covers them, and the session user is not in `dialout`.

## 4. Base: decided by data

Two candidates:

- **(a)** inference-bench's appliance builder (`crates/appliance`, 1,300 lines: manifest, ELF resolver, module closure, cpio, UKI) and its Rust PID 1 (`crates/appliance-init`, 1,600 lines), extended with a compositor, dbus, bluez and udev.
- **(b)** a minimal Debian 13: `mmdebstrap` from a package list, systemd as init, a read-only squashfs root, a dracut initrd and a UKI from `systemd-ukify`, the disk written by `systemd-repart`.

| | (a) appliance and Rust init | (b) minimal Debian |
|---|---|---|
| Where root lives | the initramfs, unpacked into RAM | a squashfs on the stick, read on demand, with a tmpfs overlay for `/etc` and `/var` |
| RAM used by the image | everything: about 2.5 to 3 GB unpacked (tools 1 GB, user space 0.9 GB, firmware and modules 0.6 GB, sources 0.35 GB) | only the pages in use; the launcher plus sway and Mesa is about 300 MB |
| Works on a 4 GB laptop | no | yes |
| Time before init runs | the firmware reads the whole 1.3 GB UKI from the stick first: about 45 s on USB 2 (30 MB/s), 13 s on a USB 3 stick (100 MB/s), plus zstd unpacking | the UKI is about 60 MB: under 1 s on USB 3, 2 s on USB 2 |
| Init to launcher (estimate) | 0.3 s to init (measured in the appliance); then dbus, udev, seat, compositor | systemd with only the units listed in section 3: 3 to 6 s to the first launcher frame |
| Libraries that are dlopened | missed by the `DT_NEEDED` resolver: Mesa DRI and Vulkan drivers and their ICD files, GBM backends, 32 SPA plugins and 44 PipeWire modules, 14 wireplumber modules, NSS modules, bluez and NetworkManager plugins. Each is a hand kept list | packages bring their own files |
| Services | the Rust init would supervise udevd, dbus, bluetoothd, NetworkManager, wpa_supplicant, pipewire, wireplumber, polkitd, udisksd, seatd and labwc, with their ordering, socket activation, dbus activation and user sessions: that is rewriting systemd and logind | systemd and logind do it; the image adds a few unit files |
| Hardware coverage | whatever the manifest lists, by hand | Debian's kernel config, firmware packages and udev rules, kept current by Debian |
| Security updates | rebuild with newer host files; no record of versions | `apt` versions are pinned in the build log; a rebuild picks up Debian security updates |
| Update path | new image; tools update into the data partition either way | same |
| Size of the download | about the same (same files, zstd either way) | about the same |
| Work | the builder and init exist, but the desktop needs about the list above, plus a seat and logind replacement | an `mmdebstrap` package list, a dozen config files, repart definitions and a build script in bash; all of it is configuration of existing tools |

**Recommendation: (b), a minimal Debian 13 with systemd, a squashfs root and a UKI.** (a) is right for a headless server that fits in RAM; a desktop with 1 GB of tools and Mesa does not fit that shape: it fails on 4 GB machines, it makes the firmware read the whole image before Linux starts, and its init would have to grow into systemd and logind. (b) is configuration, not code.

Plain `live-boot` is not used: it boots from a filesystem image found by scanning drives and brings Debian's live config scripts, a default `user` with a known password and sudo. systemd's own pieces do the same job with less: the initrd finds the root by its GPT partition type (`systemd-gpt-auto-generator`), `systemd.volatile=overlay` puts a tmpfs over the read-only root, and `systemd-repart` grows the data partition.

**Sharing with inference-bench.** (b) needs none of the appliance code, so nothing is copied. What carries over is the approach, not the crates: the UKI layout (ukify writes the same PE sections `pe.rs` writes), the QEMU check pattern of `qemu-tiny-whisper.sh` (OVMF, KVM, a console log line to wait on), and the layered settings idea. If a later slice needs the appliance builder after all (a tiny rescue initrd, say), it moves to its own small public repo with neutral crate names (`appliance`, `appliance-init`) and both projects take it as a git dependency pinned to a tag. Never a fork copy.

### Estimated size

| Part | Installed | In the squashfs (zstd) |
|---|---|---|
| Debian user space: systemd, udev, dbus, labwc, waybar, greetd, seatd, Mesa, fonts, bluez, NetworkManager, PipeWire, polkit, udisks2, foot, SDR libraries (448 packages) | 772 MB | about 230 MB |
| `git` and its dependencies (agentbench) | 144 MB | about 30 MB |
| XDG portal with the GTK file chooser (agentbench file dialogs) | 204 MB | about 55 MB |
| Kernel modules (Debian 6.12, all of them; slice 4 may trim) | 109 MB | about 100 MB (already xz compressed) |
| Firmware (GPU, Wi-Fi, Bluetooth, audio, without NVIDIA) | 485 MB | about 110 MB |
| Tools, unpacked | about 990 MB | about 404 MB (the tar.gz sizes are a fair guide) |
| Source tarballs | 350 MB | 350 MB (already compressed) |
| **Root squashfs** | | **about 1.28 GB** |
| UKI (kernel 12 MB, dracut initrd) | | about 60 MB on the ESP |

The raw image (ESP, root and a small data partition) is about 1.6 GB, and `bench-suite-usb-<tag>.img.zst` about 1.35 GB, under GitHub's 2 GiB asset limit with room for growth. A 4 GB stick is the minimum; 16 GB or more leaves space for tool updates and work. Slice 1 replaces these estimates with measured sizes.

## 5. Disk layout

A GPT disk image, written with `systemd-repart` from definitions in `usb/repart.d/` (no loop devices, no root on the build host):

| # | Partition | Type and label | Size | Contents |
|---|---|---|---|---|
| 1 | ESP | FAT32, `BENCH_EFI` | 512 MB | `EFI/BOOT/BOOTX64.EFI` (shim), `EFI/BOOT/grubx64.efi` (systemd-boot), `EFI/BOOT/mmx64.efi`, `EFI/BOOT/bench-suite.der` and `EFI/Linux/bench-suite-<tag>.efi` (the UKI); section 7 |
| 2 | Root A | `root-x86-64`, squashfs zstd, `BENCH_ROOT_A` | the squashfs, sized by `systemd-repart` | the read-only system and the seeded tools |
| 3 | Data | ext4, `BENCH_DATA` | 256 MB in the image, grown to fill the stick on first boot | everything the user changes |

`BENCH_DATA` mounts at `/var/lib/bench`. `/home/bench` is a bind mount of `/var/lib/bench/home`, so the launcher's settings, its tools folder (`~/.local/share/bench-suite/tools`, where updates go), agentbench's projects and server data, `~/.agents/skills`, each tool's settings, downloads and caches all persist. NetworkManager connections and Bluetooth pairings are bind mounted from the data partition too. The rest of `/etc` and `/var` is a tmpfs over the read-only root. On first boot `systemd-repart` grows partition 3 to the end of the stick and `systemd-growfs` grows the ext4 inside it.

**Seeded tools.** The tools in the image live under `/usr/lib/bench-suite/seed/<name>/` with a `VERSIONS` file. The launcher learns an image mode from `/etc/bench-suite/image.toml`: it merges the seed `VERSIONS` with the user's, and looks for each tool and its source in the user's tools folder first and the seed second. An update the user installs lands in the data partition and wins; removing it falls back to the seed. On the stick `system::linux_format` finds no polkit agent, so the launcher already picks the portable `tar.gz` and never tries `apt`. That is a small, tested change in `src/install.rs` and `src/source.rs` (slice 1).

**Hybrid booting.** The image is a raw disk, so `dd`, Rufus in DD mode (it reads `.zst` images since 4.7) and balenaEtcher write it as is. Etcher's SDK reads gz, bz2, xz and zip but not zstd, so the release also carries an `.img.xz` if slice 5 finds Etcher still lacks zstd. Legacy BIOS is not supported: UEFI only. Slice 2 measured it. GRUB i386-pc is 3.6 MB of files (`grub-pc-bin`, 3.2 MB installed, plus `grub2-common`), small in size, but it needs a protective MBR with boot code, a 1 MB BIOS boot partition, a second bootloader whose config must follow every UKI name, and a kernel and initrd loaded from the ESP by GRUB instead of the UKI, so the same image would boot through two different paths and only one could be checked by the Secure Boot slice. Every PC sold since about 2012 boots UEFI from USB, so the image has no legacy path and the SeaBIOS check is not run. There is no root B: updates are tools into the data partition and new stick images (section 6), so a second root would be 976 MB of dead space.

## 6. Updates

- **Tools.** When online, the launcher updates tools as it does on any Linux PC, into `~/.local/share/bench-suite/tools` on `BENCH_DATA`, keeping each new source tarball beside it. Nothing on the read-only root changes. The launcher itself updates the same way: its newer copy in the user's folder is preferred by the session start script over the seeded one.
- **New stick images.** A `usb-image` job in `.github/workflows/release.yml` runs after the `release` job on a `v*` tag, and on `workflow_dispatch` with a `tag` input for a release that already exists (it checks that tag out, so the image carries that tag's code, and only ever attaches to it). `usb/release-image.sh` pins each tool to its newest release in `usb/tools.lock` (uploaded as `bench-suite-usb-<tag>.tools.lock`), builds the signed image in a `debian:trixie` container from the secrets `BENCH_SB_KEY` and `BENCH_SB_CERT`, fails if a private key reached the root or the ESP, packages it with `usb/package-image.sh` (`zstd -19 --long=27`, sha256, an unpack check, a failure above 1.8 GiB), then runs `usb/qemu-check.sh` and `usb/sb-check.sh` with software rendering, under KVM when the runner has it and TCG otherwise. The image, its sha256, the tools.lock, the NVIDIA licence text and the version list are added to the release, and one line naming the image, its size, its sha256 and this page is added to the release notes. The release is published before the image is attached, so a red image job leaves the normal tool assets untouched and the job can be run again. The launcher in image mode shows a notice when a newer stick image exists and links to the docs page. It never rewrites the stick it is running from.
- **Moving to a new stick.** "Export my data" in the launcher writes `bench-data-<date>.tar.zst` of `/var/lib/bench` to a drive the user picks. On a new stick, the first boot offers "Import data" from any attached drive. Copying the `BENCH_DATA` partition with a disk tool also works, since the layout and the label stay the same.

## 7. Security

- No default passwords. User `bench` has a locked password and is logged in by greetd's `initial_session` on the local seat. Root is locked. There is no `sudo` and no `sshd`.
- The session is not root. Devices come through `uaccess` on the active seat, not groups.
- polkit allows the active local session to manage Wi-Fi (NetworkManager), Bluetooth and mount removable drives (udisks2), which are the defaults for an active session, and nothing else. Installing packages is not possible, which is fine: tools update into the user's folder.
- The root filesystem is read-only squashfs; anything changed in `/etc` is gone at the next boot.
- `BENCH_DATA` is not encrypted in the first slices. An optional LUKS passphrase on first boot is a later decision for the user: it protects a lost stick but adds a prompt to every boot.
- Secure Boot: the stick boots with Secure Boot on once the user enrols the bench suite key on that PC, a one time step on a blue screen at first boot. Below.

### Secure Boot

**The chain.** Every file on the ESP is checked before it runs:

| ESP file | What it is | Signed by | Checked by |
|---|---|---|---|
| `EFI/BOOT/BOOTX64.EFI` | Debian's shim (`shim-signed`) | Microsoft's third party UEFI CA | the PC's firmware, with the Microsoft keys every PC ships |
| `EFI/BOOT/grubx64.efi` | systemd-boot (`systemd-boot-efi`), under the name shim starts | the bench suite key | shim, against the keys in MOK |
| `EFI/Linux/bench-suite-<tag>.efi` | the UKI: kernel, initrd, both boot entries' command lines | the bench suite key (`ukify --signtool=sbsign`) | systemd-boot through shim's verify protocol |
| `updates/nvidia/*.ko` in the root | the NVIDIA open modules | the bench suite key (`sign-file sha256`) | the kernel, which takes MOK keys into its machine keyring |
| `EFI/BOOT/mmx64.efi` | MokManager (`shim-helpers-amd64-signed`) | Microsoft, through shim | shim |
| `EFI/BOOT/bench-suite.der` | the bench suite certificate | | read by MokManager when the user enrols it |

The kernel inside the UKI is Debian's, which also carries Debian's signature, but that does not matter here: the whole UKI is signed with our key, and our key is what shim checks. The kernel runs in lockdown `integrity` mode when it sees Secure Boot, so it refuses unsigned modules and `/dev/mem` writes. The squashfs root is not signed; it is read only and comes from the same stick, so an attacker who can rewrite it can rewrite the ESP too. dm-verity on the root would close that, and is not part of this slice.

**First boot on a PC with Secure Boot on.** The key is not enrolled yet, so shim refuses systemd-boot and shows a blue box, "Verification failed: (0x1A) Security Violation". Pressing Enter starts MokManager ("Shim UEFI key management", a 10 second count). The user then:

1. presses any key before the count ends;
2. picks **Enroll key from disk**, then `BENCH_EFI`, `EFI`, `BOOT`, `bench-suite.der`, then **Continue** and **Yes** (View key 0 shows `CN=Bench Suite Secure Boot` and the SHA1 fingerprint, which the release notes print (#1659) so the user can compare);
3. picks **Reboot**.

The stick then boots straight to the launcher on that PC every time. Enrolling from disk needs no password, because the person at the keyboard is the proof MokManager asks for. The other route, `mokutil --import` from a running Linux and a password at the next boot, is the same result in two boots and needs root, which the stick does not give the user. The launcher's Settings shows `Secure Boot: on, key enrolled`, `off, key not enrolled` and so on, read from the `SecureBoot` EFI variable and `mokutil --test-key`, and prints the three steps above when the key is not enrolled.

**If the PC refuses the stick.** Either enrol the key as above, or turn Secure Boot off in the firmware setup (usually F2 or Del at power on, under Security or Boot). Some PCs ship with Microsoft's Windows key but with the third party CA turned off, so shim itself is refused with the firmware's own message (some "Secured core" laptops, many 2022 and newer Lenovo models among them). On those, turn on "Allow Microsoft 3rd party UEFI CA" in the firmware, or turn Secure Boot off. A stick built with no key (below) also needs Secure Boot off; Settings then says `image not signed`.

**NVIDIA.** The open modules are built in the image build and signed with the same key, so on an enrolled PC they load with Secure Boot on and the default entry gives the NVIDIA driver. The kernel trusts MOK keys for modules because Debian builds it with `CONFIG_INTEGRITY_MACHINE_KEYRING` and shim sets `MokListTrustedRT` by default. "Safe graphics" (nouveau) is the fallback for older cards, not for Secure Boot.

**Why this design.** Three options were weighed:

1. Debian's own signed chain (shim, Debian's signed systemd-boot or GRUB, Debian's signed kernel). It boots with no enrolment, but Debian signs only Debian's binaries: our UKI, with our initrd and our command lines, would not be signed, and neither would the NVIDIA modules. It would mean giving up the UKI and the NVIDIA stack.
2. Debian's shim with our own key in MOK. Chosen. One enrolment per PC, and everything we build is signed.
3. Our own shim signed by Microsoft's UEFI CA. No enrolment at all, but Microsoft signs shims only for organisations that pass the shim review board, pay for an EV code signing certificate and keep an SBAT and revocation process going. That is a cost and an ongoing duty, so it is left as the user's later decision.

**Keys.** `usb/sb-keygen.sh DIR` makes an RSA 2048 key and a 20 year code signing certificate offline and says where each part goes. The private key is a secret: it lives in the CI secret `BENCH_SB_KEY` and one offline backup, never in the repo. `usb/build.sh` takes `BENCH_SB_KEY` and `BENCH_SB_CERT`, each a file path or the PEM text itself (what a CI secret gives), copies them to a folder only root can read, signs systemd-boot, the UKI with both profiles and the NVIDIA modules, checks each signature with `sbverify` and `modinfo -F signer`, and deletes the copies. With neither set the build prints that the image is unsigned and needs Secure Boot off, and the ESP gets an unsigned systemd-boot as `grubx64.efi` behind shim, which boots any PC with Secure Boot off as before. If the key ever leaks, make a new one: every user enrols the new certificate once, and should delete the old one with MokManager's **Delete MOK**.

## 8. Slices

Filed in backlog with goal g1, each with a self-contained body.

| # | Issue | Slice | Depends on | Check |
|---|---|---|---|---|
| 1 | #1655 | Image with the launcher and every tool, image mode in the launcher, boots to the launcher in QEMU, CI build | | QEMU `screendump` of the launcher and two tools in tabs, never the user's display; boot time and sizes recorded here |
| 2 | #1656 | Persistence partition and the hybrid USB layout | #1655 | a setting and a file survive a reboot in QEMU; `BENCH_DATA` grows to fill a 16 GB disk |
| 3 | #1657 | Hardware: udev rules, Bluetooth, serial, SDR, audio, Wi-Fi | #1656 | services up and rules verified in QEMU; real devices by a hand check list for the user |
| 4 | #1658 | GPU coverage: Mesa, nouveau, NVIDIA optional | #1655 | virgl and llvmpipe paths screendumped in QEMU; hand check list for real GPUs |
| 5 | #1659 | Release job, moving data to a new stick, the docs page on benchsuite.net | #1656, #1657, #1658 | a `workflow_dispatch` run makes the asset and its sha256; export and import tests; the page at 1280x800 and 390x844 |
| 6 | #1660 | Secure Boot | #1655 | OVMF with Secure Boot keys boots the image and refuses a tampered UKI; section 15 |

## 9. Slice 2, measured

`usb/repart.d/` now writes three partitions and `usb/qemu-check.sh` writes the image to a 16 GB sparse file (`dd conv=sparse`), boots it twice under OVMF and checks the result from a `bench-report` line the image prints on the serial console (`usb/rootfs/usr/lib/bench-suite/report`).

| Partition | Label | Size in the image | After first boot on 16 GB |
|---|---|---|---|
| 1 | `BENCH_EFI` (FAT32) | 512 MiB (536,870,912 B) | same |
| 2 | `BENCH_ROOT_A` (squashfs zstd) | 976,703,488 B | same |
| 3 | `BENCH_DATA` (ext4) | 256 MiB (268,435,456 B) | 15,665,225,728 B, filesystem 15,400,771,584 B |

The raw image is 1,783,078,912 B with the GPU slice's packages. **First boot grow time:** `bench-grow-data.service` (`systemd-repart` growing partition 3) ran 0.4 to 0.7 s, and `systemd-growfs` 0.02 to 0.6 s; the grown partition fills 98.8% of the stick (15.67 of 17.18 GB, the rest is the ESP and root). The second boot grows nothing and reports the same sizes.

Growing is done by a small unit, `bench-grow-data`, that runs `systemd-repart` against the disk holding `BENCH_DATA` with `usr/lib/bench-suite/repart.d/30-data.conf`, before `var-lib-bench.mount`, whose fstab line has `x-systemd.growfs`. `/home/bench`, NetworkManager's `system-connections` and `/var/lib/bluetooth` are bind mounts of folders on `BENCH_DATA`, made at build time and owned by `bench`.

**Persistence check:** in the first boot the check opens the launcher settings, turns off "keep source with every install" and creates `~/persist-check` in a `foot` terminal, then powers the VM off over QMP. After the second boot the report must show the file present and `source.keep` stored as `0`, and the screendump `20-second-boot.png` is taken. The checks run in the `usb-image` CI job. The SeaBIOS check does not exist because legacy boot was dropped (section 5).

## 10. Slice 1, measured

Built on 30 Nov 2026 from `usb/tools.lock` (every tool at its newest release, cambench skipped as it has no release) with `usb/build.sh` in a `debian:trixie` container, and booted by `usb/qemu-check.sh` (OVMF, KVM, `virtio-vga`, 4 GB RAM, 4 vCPUs, no network). The `usb-image` job in `.github/workflows/ci.yml` runs the same two scripts on `workflow_dispatch` and every Monday, and uploads the screendumps, the serial log and the build log.

**How to build and check:**

```
docker run --rm --privileged --device /dev/kvm -v "$PWD":/src -w /src debian:trixie bash -c '
  apt-get update && apt-get install -y --no-install-recommends mmdebstrap systemd-ukify systemd-repart \
    systemd-boot-efi squashfs-tools dosfstools mtools curl ca-certificates zstd qemu-system-x86 ovmf bc
  usb/build.sh --out /tmp/usb && usb/qemu-check.sh /tmp/usb/bench-suite-usb.img /tmp/usb/check'
```

`--launcher target/release/bench-suite` puts a local launcher build in the image instead of the pinned release (the image mode lands in the launcher after v0.9.1, so until the next release the check needs it). `usb/pin.sh` refreshes the lock file.

**Sizes:**

| Part | Size |
|---|---|
| Root file tree before compression (250 Debian packages, kernel modules 108 MB, the seed) | 1,954 MB |
| Seed: 15 tools unpacked and their source tarballs | 1,318 MB |
| Root squashfs (zstd) | 851 MB |
| UKI (Debian 6.12 kernel and the dracut initrd) | 50 MB |
| ESP (fixed size) | 512 MB |
| Raw image (ESP and root, no data partition yet) | 1,430 MB |
| Raw image, `zstd -19 --long=27` | 932 MB |

The root squashfs is 851 MB against the 1.28 GB estimate in section 4 because there is no firmware, Bluetooth, NetworkManager, PipeWire, portal or `git` yet; those come with slices 3 and 4. Most of the ESP is empty and slice 2 can shrink it.

**Boot time:** the launcher writes `bench-suite: first frame <uptime>s after kernel start` to the journal on its first frame in image mode, and journald forwards it to the serial console. Over seven boots it was 5.0 to 8.2 s (systemd says kernel 1.5 to 1.9 s, initrd 1.4 to 1.5 s, user space 1.2 to 1.8 s; the rest is greetd, sway and the launcher on llvmpipe). From QEMU start, including OVMF and systemd-boot, it was 9 to 12 s.

**What the screendumps show** (`docs/design/usb-image/`):

- `01-launcher.png`: the launcher full screen as the first sway tab, 15 of 16 tools installed from the seed with their versions, cambench offered for install. The update check fails with no network, as expected.
- `02-calcbench.png`: calcbench started from its launch button, in a second tab.
- `03-gcad.png`: gcad started from the launcher, in a third tab, with its first run help.
- `04-launcher-with-tabs.png`: back on the launcher with Super+1, gcad and calcbench marked running, the tooltip naming `/usr/lib/bench-suite/seed/gcad/gcad`.

The check fails when the first frame line does not show within the timeout, or when two screendumps are identical (a launch that changed nothing).

**Notes from the build:**

- greetd in Debian runs on VT 7 (its unit conflicts with `getty@tty7`); with `vt = 1` it raced `getty@tty1` and one boot in three stopped at a black screen. The image uses VT 7 and masks `getty@tty1`.
- Files copied from the repo into the root must be owned by root: a plain `cp -a` from a user checkout made `/etc` writable by `bench`.
- The launcher in image mode reads `seed` from `/etc/bench-suite/image.toml`. Seeded tools are not treated as system installs even though they sit under `/usr`, so the launcher updates them into `~/.local/share/bench-suite/tools`, and an update of the launcher itself goes there too; `/usr/lib/bench-suite/launch` starts that copy when it exists.

![launcher](usb-image/01-launcher.png)
![calcbench](usb-image/02-calcbench.png)
![gcad](usb-image/03-gcad.png)
![launcher with tabs](usb-image/04-launcher-with-tabs.png)

## 11. Slice 4, GPU coverage

**What changed.** The image now installs `mesa-libgallium`, `firmware-amd-graphics`, `firmware-intel-graphics` and `firmware-nvidia-graphics` (build.sh adds the `non-free-firmware` component). The rest of the open stack was already there from slice 1. The launcher prints one line to stderr at start, which journald forwards to the serial console, and shows it in Settings under "renderer":

```
bench-suite: gpu <adapter> | backend <Vulkan|Gl> | type <DiscreteGpu|IntegratedGpu|VirtualGpu|Cpu|Other> | driver <driver and version>
```

A hand check on a real PC is one photo of Settings, or `journalctl | grep "bench-suite: gpu"` in a terminal (right click the desktop, Terminal).

**QEMU checks** (`GPU=llvmpipe|virgl usb/qemu-check.sh IMAGE OUTDIR`; it fails when the gpu line is missing, and `EXPECT_ADAPTER=<text>` fails when the adapter does not match). Both paths booted the same image, launched calcbench and gcad from the launcher and screendumped each tab (`docs/design/usb-image/gpu-*`):

| Path | QEMU device | Adapter line | First frame |
|---|---|---|---|
| llvmpipe | `virtio-vga`, `-display none` | `llvmpipe (LLVM 19.1.7, 256 bits)`, Vulkan (lavapipe), type Cpu | 9.2 s |
| virgl | `virtio-vga-gl`, `-display egl-headless` | `virgl (<host GPU>)`, GL 4.2 Core Profile, Mesa 25.0.7 | 5.6 s |

virgl gives wgpu only GL, so wgpu uses its GL backend there; the launcher and gcad render the same. Under `egl-headless` QMP `screendump` has no surface, so the virgl path adds a VNC listener on 127.0.0.1 and `usb/vnc-shot.py` saves the frame. The check also opens Settings (renderer line) and starts gcad on `/usr/share/bench-suite/examples/lid.gcad`, a small part baked into the image, from a foot terminal; the 3D view renders it on both paths (47k triangles, 1.0k edges; draw 0.3 ms on virgl, about 14 ms on llvmpipe). The check needs python3 with Pillow for the virgl frames, added to the CI apt list.

![llvmpipe launcher](usb-image/gpu-llvmpipe-01-launcher.png)
![llvmpipe settings](usb-image/gpu-llvmpipe-05-settings-renderer.png)
![llvmpipe gcad model](usb-image/gpu-llvmpipe-06-gcad-model.png)
![virgl launcher](usb-image/gpu-virgl-01-launcher.png)
![virgl settings](usb-image/gpu-virgl-05-settings-renderer.png)
![virgl gcad model](usb-image/gpu-virgl-06-gcad-model.png)

**Sizes** (same build, with the firmware packages): root file tree 2,143 MB (was 1,954 MB), raw image 1,514 MB (was 1,430 MB), `zstd -19 --long=27` 1,013 MB (was 932 MB).

**Proprietary NVIDIA: decision.** Superseded by section 13: the stack is in the default image, with a "Safe graphics" boot entry, not a separate download.

**Hand check list** (one photo of Settings per machine showing the renderer line; also open a model in gcad and orbit it):

1. AMD laptop: expect `AMD Radeon ...`, Vulkan, driver radv.
2. Intel laptop: expect `Intel(R) ... Graphics`, Vulkan, driver anv (hasvk or crocus GL on older chips is fine).
3. NVIDIA desktop: see section 13 for both boot entries.
4. A PC with no usable GPU driver: expect llvmpipe, a slow launcher but a launcher.

A black screen on any of these is the failure to report; add the model and `lspci -nn` output.

## 12. Desktop: labwc and a taskbar, measured

Section 2 has the design. Built and checked on 30 Nov 2026 with the same `tools.lock` as slice 4.

**What the check does now.** `usb/qemu-check.sh` drives the desktop the way a mouse user would. It launches calcbench from its card, goes back with the taskbar's **Bench Suite** button, launches gcad, brings calcbench forward with its taskbar button, holds Alt and presses Tab, then brings gcad forward from the taskbar and clicks the close button in its title bar. It fails when gcad's taskbar slot is not empty after that click. It then opens Settings, starts gcad on `lid.gcad` from a terminal, and at the end powers the VM off through the taskbar's Power menu, not through QMP, which proves `systemctl poweroff` works for `bench` with no root. The gpu line and the persistence checks are unchanged. Both paths passed:

| Path | Adapter | First frame |
|---|---|---|
| llvmpipe | `llvmpipe (LLVM 19.1.7, 256 bits)`, Vulkan | 4.9 to 7.4 s over four boots |
| virgl | `virgl (<host GPU>)`, GL 4.2 | 5.0 s first boot |

**Sizes** (343 Debian packages, was 255): root file tree 2,265 MB (was 2,143 MB), root squashfs 1,017 MB (was 977 MB), raw image 1,823 MB (was 1,783 MB), `zstd -19 --long=27` 1,053 MB (was 1,013 MB). waybar brings GTK 3 and the audio client libraries it links, about 40 MB compressed in all. Section 13 has the sizes with the NVIDIA stack on top.

![launcher with the taskbar](usb-image/desktop-01-launcher.png)
![calcbench and gcad on the taskbar](usb-image/desktop-03-calcbench-and-gcad.png)
![alt tab](usb-image/desktop-05-alt-tab.png)
![gcad closed from its title bar](usb-image/desktop-06-gcad-closed.png)
![desktop menu](usb-image/desktop-menu.png)
![power menu](usb-image/desktop-13-power-menu.png)
![virgl gcad model](usb-image/desktop-virgl-08-gcad-model.png)

## 13. NVIDIA driver stack (#1662)

**What is in the image.** `usb/nvidia.sh` runs as an mmdebstrap customize hook (`build.sh` skips it with `NVIDIA=0`). Everything comes from NVIDIA's own Debian 13 repository (`developer.download.nvidia.com/compute/cuda/repos/debian13`, keyring `cuda-keyring_1.1-1_all.deb` checked by sha256) at one pinned version, **620.70.10**. Debian's own non-free packages were the first choice, but trixie (and trixie-backports) has 550.163.01, which does not support Blackwell cards (RTX 50 series), so NVIDIA's repo is used instead; the open modules come as `nvidia-kernel-open-dkms` source either way.

| Part | Package | Notes |
|---|---|---|
| Open kernel modules: `nvidia`, `nvidia-modeset`, `nvidia-drm`, `nvidia-uvm`, `nvidia-peermem` | built from `nvidia-kernel-open-dkms` | `make modules` in the chroot against `linux-headers-<image kernel>`, debug symbols stripped, installed to `updates/nvidia`; headers, gcc, g++ and make are purged afterwards |
| GSP firmware | `firmware-nvidia-gsp` | 99 MB |
| CUDA | `libcuda1`, `libnvidia-ptxjitcompiler1`, `libnvidia-gpucomp` | `libcuda.so.1` for ngrind's CUDA backend (it loads prebuilt fatbins, so it needs nothing more) and inference-bench (which still fetches NVRTC into its cache on first use, so it needs a network the first time) |
| Vulkan ICD | `nvidia-vulkan-icd`, `libnvidia-rtcore`, `libnvidia-glvkspirv` | `/usr/share/vulkan/icd.d/nvidia_icd.json` |
| EGL, GLX, GLES and GBM | `nvidia-egl-icd`, `libegl-nvidia0`, `libglx-nvidia0`, `libgles-nvidia2`, `libnvidia-allocator1`, `libnvidia-egl-gbm1`, `libnvidia-egl-wayland21` | glvnd vendor files beside Mesa's, so the same apps pick whichever driver owns the card |
| `nvidia-smi` | from `nvidia-driver-cuda`, binary only, with `libnvidia-ml1` | the rest of that package (MPS, OpenCL, NVENC, persistenced) is left out |
| udev and modprobe | `nvidia-kernel-support`, `nvidia-modprobe` | NVIDIA's `/etc/modprobe.d/nvidia.conf` blacklists nouveau for every boot, so the image replaces it with its own (`usb/rootfs/etc/modprobe.d/nvidia.conf`: `nvidia-drm modeset=1 fbdev=1`) and leaves the blacklist to the boot entry |

**Licence.** The NVIDIA Driver License from the package copyright file is in the image at `/usr/share/bench-suite/nvidia/LICENSE`, and `build.sh` writes it beside the image as `NVIDIA-LICENSE.txt`, which the CI job uploads with the image (the release job in #1659 should publish it as `bench-suite-usb-<tag>.NVIDIA-LICENSE.txt`). The module source the `.ko` files were built from is kept at `/usr/share/bench-suite/nvidia/open-gpu-kernel-modules-620.70.10.tar.xz` (13 MB), with `VERSION` naming the upstream tag, per section 2.4 of inference-bench `bare-metal.md`.

**Checks in the build** (`nvidia.sh` fails the build on any of them): the `vermagic` of all four main modules equals the image kernel's (`6.12.117+deb13-amd64 SMP preempt mod_unload modversions`); `modinfo -n nvidia` resolves to the module built here; `ldconfig -p` lists `libcuda.so.1`; the Vulkan ICD, the EGL vendor file, the GBM platform file, `libGLX_nvidia.so.0`, `nvidia-smi` (with no missing libraries under `ldd`) and the GSP firmware for 620.70.10 are present.

**Boot entries.** The UKI is a multi-profile UKI (`ukify --profile` and `--join-profile`, systemd 257); systemd-boot lists each profile as an entry and the loader waits 3 seconds.

| Entry | Command line adds | NVIDIA card | Other card |
|---|---|---|---|
| Bench Suite (default) | `bench.graphics=default module_blacklist=nouveau,nova_core` | `nvidia` binds through its PCI alias, `nvidia-drm` follows (softdep) with KMS on; CUDA, NVIDIA Vulkan and EGL | the module does not bind and is never loaded |
| Bench Suite (Safe graphics) | `bench.graphics=safe module_blacklist=nvidia,nvidia_drm,nvidia_modeset,nvidia_uvm,nvidia_peermem` | nouveau with NVK (Turing and newer), nouveau GL or llvmpipe on older cards | same as default |

The NVIDIA modules are left out of the initrd (`omit_drivers` in `10-bench.conf`), so they load from the root after udev starts, where the blacklist applies. labwc runs on the NVIDIA driver through GBM (`libnvidia-egl-gbm1`, `nvidia-drm modeset=1`). The session logs one line before labwc starts:

```
bench-suite session: graphics entry=<default|safe> nvidia=<loaded|not-loaded> nouveau=<loaded|not-loaded> drm=<driver of each DRM card>
```

**QEMU check.** `ENTRY=default|safe usb/qemu-check.sh` writes `timeout menu-force` to the copy of the stick's `loader.conf`, screendumps the menu, picks the entry with the arrow keys and fails if the graphics line names another entry or shows `nvidia=loaded`. Both entries passed every check of sections 9, 11 and 12 on llvmpipe, on the image built from the merge with the labwc desktop: launcher, calcbench, back to the launcher and calcbench forward from the taskbar, Alt+Tab, gcad closed from its title bar button, Settings, gcad on the example part, power off from the taskbar's Power menu, and persistence over a second boot:

| Entry | graphics line, both boots | First frame |
|---|---|---|
| default | `entry=default nvidia=not-loaded nouveau=not-loaded drm=virtio-pci` | 8.5 s |
| safe | `entry=safe nvidia=not-loaded nouveau=not-loaded drm=virtio-pci` | 12.0 s |

The first frame times are from two VMs booting at once on the same host while two image builds had just finished, so they are slower than section 12's single runs.

virgl was not run this time. The host side of virgl renders on the host GPU, which on the desktop that built this is an NVIDIA card in use. With the host EGL forced to Mesa software (llvmpipe, no `/dev/dri` in the container) QEMU starts and the guest negotiates `VIRTIO_GPU_F_VIRGL`, but the guest's EGL device query fails and wgpu falls back to llvmpipe, so that run proves nothing about virgl. The virgl path is unchanged by this work (no Mesa package changed and the NVIDIA modules do not bind to virtio), and the `usb-image` CI job can run `GPU=virgl` on a runner where a GPU is free.

![boot menu](usb-image/nvidia-boot-menu.png)
![default entry launcher](usb-image/nvidia-default-01-launcher.png)
![default entry, gcad closed from its title bar](usb-image/nvidia-default-06-gcad-closed.png)
![default entry gcad](usb-image/nvidia-default-08-gcad-model.png)
![safe entry launcher](usb-image/nvidia-safe-01-launcher.png)
![safe entry, gcad closed from its title bar](usb-image/nvidia-safe-06-gcad-closed.png)
![safe entry gcad](usb-image/nvidia-safe-08-gcad-model.png)

**Size** (both built on 30 Nov 2026 from the merged tree with the same `tools.lock`, package list and launcher, `NVIDIA=0` for the first; the first matches section 12):

| | Without NVIDIA | With NVIDIA | Added |
|---|---|---|---|
| Root file tree | 2,265,010,614 B | 2,818,245,804 B | 553 MB |
| Root squashfs (partition 2) | 1,016,635,392 B | 1,229,606,912 B | 213 MB |
| UKI | 49,981,952 B | 49,981,440 B | 0 |
| Raw image | 1,823,010,816 B | 2,035,982,336 B | 213 MB |
| `zstd -19 --long=27` (the release asset) | 1,053,460,724 B | 1,258,560,583 B | 205 MB |

The release asset is 1.17 GiB, under the 1.8 GiB limit from #1659 by 0.63 GiB. The raw image is 1.90 GiB once unpacked, which is what lands on the stick; a 4 GB stick is still enough. The biggest parts are `libnvidia-gpucomp` (130 MB), `libcuda` (101 MB), the GSP firmware (99 MB), `libnvidia-ptxjitcompiler` (42 MB), `libnvidia-rtcore` (37 MB) and the modules (35 MB).

**Hand check on real hardware** (one photo per step; the graphics line is in `journalctl -t bench-session`, open a terminal from the desktop menu or with Super+Enter):

1. NVIDIA desktop, Turing (RTX 20 series) or newer, default entry:
   - the graphics line shows `entry=default nvidia=loaded nouveau=not-loaded drm=nvidia`;
   - `nvidia-smi` in a terminal lists the card with driver 620.70.10 and the CUDA version it supports;
   - Settings shows the renderer as the NVIDIA card, Vulkan, driver `NVIDIA 620.70.10`;
   - ngrind on its CUDA backend finds the card and runs;
   - gcad opens `/usr/share/bench-suite/examples/lid.gcad` and orbits it smoothly.
2. The same PC, "Safe graphics" from the boot menu (hold an arrow key while the stick boots if the menu has already gone):
   - the graphics line shows `entry=safe nvidia=not-loaded nouveau=loaded drm=nouveau`;
   - Settings shows `NVK ...`, Vulkan; `nvidia-smi` fails with "couldn't communicate with the NVIDIA driver", as expected.
3. An NVIDIA card older than Turing (GTX 10 series or older) on the default entry: the open modules refuse it. Note whether the launcher still comes up (llvmpipe through simpledrm or efifb is expected, or a black screen); then confirm "Safe graphics" gives nouveau.
4. AMD laptop, default entry: graphics line `nvidia=not-loaded drm=amdgpu`, renderer radv.
5. Intel laptop, default entry: graphics line `nvidia=not-loaded drm=i915` (or `xe`), renderer anv.
6. An Optimus laptop (Intel or AMD iGPU with an NVIDIA dGPU), default entry: the launcher on the iGPU, `nvidia-smi` lists the dGPU.

## 14. The PC's own disks (#1676)

The stick lists the PC's other disks (internal and external) in the launcher's **Disks** page and remembers each one it mounted by filesystem UUID, with the folder it mounted at. On the next boot, on this PC or another, every remembered disk that is present mounts at the same folder with no click.

**Parts.**

| Part | Where | Job |
|---|---|---|
| `bench-disks` | `crates/bench-disks`, installed at `/usr/lib/bench-suite/bench-disks` | the engine, a udisks2 backend over zbus and a small CLI; `bench-disks run` is the user service |
| `bench-disks.service` | `/usr/lib/systemd/user/`, enabled globally | started by the `bench` session; mounts the known disks at start and on every udisks2 `InterfacesAdded` or `InterfacesRemoved` signal, no polling |
| polkit rule | `/etc/polkit-1/rules.d/50-bench-disks.rules` | lets `bench` mount, unmount, unlock and edit udisks fstab entries with no password |
| udev rule | `/usr/lib/udev/rules.d/70-bench-disks.rules` | runs `bench-disks probe` as root on ext3, ext4, exfat and ntfs devices and sets `BENCH_DISKS_DIRTY` |
| Disks page | `src/disks.rs` | one card per disk; calls the CLI in a thread, never blocks a frame; also opened by **Disks** on the taskbar (`/usr/lib/bench-suite/open-disks`) |

Packages added: `udisks2`, `exfatprogs`, `btrfs-progs`, `xfsprogs`, `f2fs-tools`, `cryptsetup-bin`. `ntfs-3g` is not needed: Debian 13's kernel has the `ntfs3` driver, and `bench-disks` falls back to `ntfs-3g` only when the module is missing and the tool is installed.

**The registry.** `/var/lib/bench/disks.toml` on `BENCH_DATA` (a link to `/var/lib/bench/disks/disks.toml`, so the `bench` user can replace it atomically). It is written with a temp file, `fsync` and `rename` under a lock, so it is never half written, and it is part of "Export my data" with the rest of `/var/lib/bench`. Tools may read it; only `bench-disks` writes it.

```toml
tools_dir = "/media/bench/card_7f3fecaf/bench-tools"

[[disks]]
uuid = "1a2b3c4d-5e6f-4a8b-9c0d-112233445566"
label = "PHOTOS"
fstype = "ext4"
path = "/media/bench/photos_1a2b3c4d"
writable = false
auto = true
last_seen = "2026-11-30"
```

| Key | Meaning |
|---|---|
| `uuid` | the filesystem UUID (`ID_FS_UUID`), the only key a disk is matched by; never `/dev/sdX` |
| `label`, `fstype`, `last_seen` | refreshed each time the disk is seen |
| `path` | where it mounts, `/media/bench/<label>_<uuid start>` by default; the user can change it to any folder under `/media`, `/mnt` or `/home/bench` |
| `writable` | false until the user turns on **Allow writes** |
| `auto` | true once the user mounted it; mount it whenever it is present |
| `tools_dir` | set by **Use this disk for tool data**; the launcher passes it to every tool it starts as `BENCH_TOOLS_DIR` (inference-bench model folders are the first user) |

A disk that is not present keeps its entry and shows as "not in this machine"; its empty mount folder is removed. When a recorded path is in use by another disk or folder, the disk mounts at `<path>-2` (then `-3`) and that is recorded, so nothing is ever mounted over something else. **Forget** unmounts the disk and removes its entry (and `tools_dir` if it pointed there).

**How a mount happens.** `bench-disks` adds an fstab configuration item to the udisks2 block object (`UUID=<uuid> <path> <type> ro|rw,nosuid,nodev,noauto,nofail`), then calls `Filesystem.Mount`, which mounts at that path and creates the folder; the item is removed on unmount. The options are only ever in udisks' fstab entry, nothing else in `/etc` changes, and `/etc` is a tmpfs anyway.

**Read-only by default, and why.** A disk from another PC usually belongs to another operating system. Writing to it from a stick risks that system's data: Windows with Fast Startup leaves NTFS hibernated, and a Linux disk may be part of a system with its own idea of what is on it. So a disk mounts read-only until the user says otherwise, per disk, and that choice is remembered. A disk whose journal is dirty (ext3 and ext4 `needs_recovery`, exfat `VolumeDirty`, ntfs `$Volume` dirty flag) mounts read-only even with writes allowed, with `noload` on ext4 (and `norecovery` on xfs, `rescue=nologreplay` on btrfs) so mounting does not replay the journal either, and the page says "mounted read-only because the disk was not shut down cleanly". While it is mounted that way the switch reads "allow writes: needs a clean disk" and is disabled. Nothing in this feature formats, repartitions or checks a disk.

A freshly made ext4 or xfs disk has a top folder owned by root. With writes allowed the user can write wherever the disk's own permissions let them, and the page says when the top folder belongs to another user; `bench-disks` does not change ownership on another system's disk.

**Never touched.** The stick's own partitions (any partition on the disk that holds `BENCH_DATA`, and anything labelled `BENCH_EFI`, `BENCH_ROOT_A` or `BENCH_DATA`), EFI system partitions of other systems, swap and devices with no filesystem are not listed. LVM, RAID and filesystems outside the list are listed as "not supported yet" with no Mount button.

**Filesystems.** ext2, ext3, ext4, xfs, btrfs, f2fs, vfat, exfat, ntfs. LUKS volumes show a passphrase field; the passphrase goes to udisks over stdin of the CLI and D-Bus, is unlocked read-only and is never written anywhere. The cleartext filesystem then shows as its own disk.

**QEMU checks**, run on 30 Nov 2026 with `usb/disks-vm.sh` and `usb/disks-qmp.sh` on the image built from this branch (KVM, `virtio-vga`, every disk an image file made by the script: ext4 `PHOTOS` with `hello.txt`, exfat `CARD`, ntfs `WINDOWS` made with `mkntfs` and `ntfscp`, ext4 `SPARE`, ext4 `DIRTY`). The VM is driven only through QMP clicks and keys; `usb/disks-guest.sh`, copied to the data partition, logs what it sees to the serial console as `bench-check:` lines.

| Step | Result |
|---|---|
| Boot with ext4, exfat, ntfs; **Disks** on the taskbar | the page opens and lists all three, none mounted |
| Mount each with its button | udisks mounts them at `/media/bench/photos_1a2b3c4d`, `card_ef1ffa3d`, `windows_4cc42aac`; `hello.txt` reads on ext4 and ntfs; `touch` is refused on all three (`mode=ro`) |
| **Allow writes** on CARD | remounted `rw`, a write from the terminal succeeds |
| Power off, boot with the drives in reverse order (ntfs is now `vdb`, ext4 `vdd`) | all three mount at their recorded paths 4.7 s after kernel start with no click, CARD writable and the others read-only |
| A copy of the stick with fresh firmware variables, booted with SPARE and PHOTOS ("another machine") | PHOTOS mounts at its path; SPARE is listed and left unmounted; CARD and WINDOWS show as "not in this machine" |
| DIRTY mounted with writes allowed, a writer running, QEMU killed | `needs_recovery` set on the image; next boot it mounts read-only with `noload` and the page shows the message; a write is refused |
| **Use this disk for tool data** on CARD, then gcad from the launcher | registry `tools_dir` set, gcad's environment has `BENCH_TOOLS_DIR=/media/bench/card_7f3fecaf/bench-tools` |
| **Open** | foot in the disk's folder (the image ships no file manager) |
| **Forget** on DIRTY | unmounted, entry gone, the card goes back to "not mounted" |
| **Unmount** on a disk the service mounted by itself after a reboot | buttons are live as soon as the page opens; the disk unmounts and stays unmounted until it is unplugged or the PC restarts (the held list is in `$XDG_RUNTIME_DIR/bench-disks-held`) |
| 390x844 VM (`XRES=390 YRES=844`) | header buttons on their own row, cards and buttons wrap, nothing cut off |

The egui test `the_disks_page_fits_phone_and_desktop` lays the page out at 1280x800, 390x844 and 412x900, and the engine tests in `crates/bench-disks` cover the rules above with a fake udisks backend.

![disks from the taskbar](usb-image/disks-a01-disks-taskbar.png)
![CARD with writes allowed](usb-image/disks-a06-card-writable.png)
![after a reboot with the drives swapped](usb-image/disks-b01-reboot-swapped.png)
![another machine](usb-image/disks-c01-other-machine.png)
![a dirty ext4 disk](usb-image/disks-d02-dirty-readonly.png)
![the writes switch on a dirty disk](usb-image/disks-dirty-switch-1280x800.png)
![the writes switch on a dirty disk, phone width](usb-image/disks-dirty-switch-390x844.png)
![phone width](usb-image/disks-n02-phone-card.png)
![tool data on a disk, phone width](usb-image/disks-n03-phone-tools-dir.png)

**Size** (same `tools.lock`, NVIDIA on, compared with section 13):

| | Section 13 | With disks | Added |
|---|---|---|---|
| Debian packages | 363 | 427 | 64 |
| Root squashfs (partition 2) | 1,229,606,912 B | 1,271,869,440 B | 42 MB |
| Raw image | 2,035,982,336 B | 2,078,244,864 B | 42 MB |
| `zstd -19 --long=27` (the release asset) | 1,258,560,583 B | 1,301,609,838 B | 43 MB |

The release asset is 1.21 GiB, 0.59 GiB under the 1.8 GiB limit. Most of the 64 packages are pulled in by `xfsprogs` (Python 3 for `xfs_scrub_all`, libicu) and by udisks2's libblockdev crypto plugin (libnss3, gpgme).

**Hand checks on real hardware.** One photo of the Disks page per step.

1. A Windows PC with Fast Startup on: the NTFS partition lists with its label, mounts read-only and files open. Turn on **Allow writes** and note what happens on the hibernated volume (a refusal from udisks is the safe outcome; a writable mount is a bug to file).
2. The same PC: its EFI partition does not show. Its recovery partition is NTFS and does show; confirm it mounts read-only.
3. A Linux PC: its ext4 or btrfs root mounts read-only; nothing under it changes (`ls -la` before and after on the PC itself).
4. A USB stick formatted exfat in a camera: mounts, **Allow writes**, copy a file, **Unmount**, pull it, plug it back: it remounts at the same folder by itself.
5. Move the bench stick to a second PC with the same USB disk plugged in: the disk mounts at the same folder with no click.
6. A LUKS disk: passphrase, unlock, the inner filesystem lists and mounts read-only; reboot and confirm the passphrase is asked again.
7. An LVM or RAID member: listed as "not supported yet", no Mount button.

## 15. Secure Boot (#1660), measured

Section 7 has the design. Built on 1 Dec 2026 from this branch with the same `tools.lock` as section 14, once with a throwaway test key (`usb/sb-keygen.sh`, `CN=Bench Suite Test Key`, kept outside the repo) and once with no key.

**Image changes.** Packages added: `shim-signed`, `shim-helpers-amd64-signed`, `systemd-boot`, `systemd-boot-efi`, `mokutil` (nine Debian packages with their dependencies, 436 in all). The signed image's raw size is 2,080,153,600 B, 1.9 MB over section 14; the UKI grows by its signature. The build log shows each signature checked:

```
secure boot: signing with subject=CN=Bench Suite Test Key
nvidia: nvidia signed by Bench Suite Test Key   (and nvidia-modeset, nvidia-drm, nvidia-uvm)
secure boot: shim, systemd-boot and the UKI are signed; users enrol EFI/BOOT/bench-suite.der once
```

`bench-report` prints one more line on the serial console, `bench-report: secureboot=<on|off> key=<enrolled|not-enrolled|no-cert> lockdown=<none|integrity>`, and the launcher logs `bench-suite: Secure Boot: <state>`.

**QEMU check.** `usb/sb-check.sh SIGNED_IMAGE OUTDIR [UNSIGNED_IMAGE]` runs seven boots on OVMF (`OVMF_CODE_4M.secboot.fd` with SMM, `OVMF_VARS_4M.ms.fd` holding Microsoft's keys, KVM, `virtio-vga`), drives every screen over QMP and fails on any step below. Without `UNSIGNED_IMAGE` it strips the signatures from a copy with `sbattach --remove`, which is what the `usb-secureboot` CI job does: it makes a key for the run with `usb/sb-keygen.sh`, builds, deletes the key and runs the check.

| # | Boot | Result |
|---|---|---|
| 1 | signed stick, Microsoft keys, first boot | firmware runs shim; shim refuses systemd-boot with "Verification failed: (0x1A) Security Violation"; Enter starts MokManager; the check enrols `EFI/BOOT/bench-suite.der` from disk and reboots |
| 1 | the same VM after the reboot | default entry, launcher first frame 8.4 s after kernel start; `secureboot=on key=enrolled lockdown=integrity`; Settings says "Secure Boot: on, key enrolled" |
| 1 | NVIDIA modules, same boot | `modprobe` of `nvidia`, `nvidia_modeset`, `nvidia_drm` and `nvidia_uvm`: each signer is the image key, and with lockdown `integrity` on the kernel loads each module far enough to run its init, which stops with "No such device" because QEMU has no NVIDIA card |
| 2 | Safe graphics entry, Secure Boot on | boots; `entry=safe nvidia=not-loaded`, `secureboot=on key=enrolled` |
| 3 | 390x844 display | Settings fits and reads "on, key enrolled" |
| 4 | one byte of the UKI flipped (byte 25,848,100) | systemd-boot asks shim, which says "Verification failed: Security Policy Violation", and systemd-boot prints "Error loading \EFI\Linux\bench-suite-v0.9.1.efi: Security violation"; no kernel starts in 15 s |
| 5 | unsigned image, Secure Boot on | shim refuses with "Verification failed: (0x1A) Security Violation", then only MokManager; no kernel starts |
| 6 | unsigned image, Secure Boot off (`OVMF_CODE_4M.fd`) | boots to the launcher as before, `secureboot=off key=no-cert` |
| 7 | signed image, Secure Boot off, nothing enrolled | boots; Settings says "off, key not enrolled" with the three steps |

`usb/qemu-check.sh` (sections 9 to 13) passed on the signed image with Secure Boot off for both entries (first frame 7.0 s default, 6.6 s safe) and on the unsigned image (6.0 s): tools, taskbar, Alt+Tab, settings, persistence over a second boot. Its settings click now finds the dialog in the screendump, since the dialog's height depends on the Secure Boot state. The egui test `settings_show_secure_boot_and_the_enrol_steps_on_phone_and_desktop` lays Settings out at 1280x800, 390x844 and 412x900 with the key enrolled and not, and again over the System tab in image mode (where the phone header puts its buttons on a second row), and the settings dialog now narrows to fit a phone (it was a fixed 420 px, wider than 390).

![shim refuses before the key is enrolled](usb-image/sb-01-shim-refuses-before-enrol.png)
![MokManager](usb-image/sb-03-mok-menu.png)
![enrol from disk](usb-image/sb-04-mok-file-pick.png)
![the key MokManager shows](usb-image/sb-05-mok-view-key.png)
![Settings after enrolment](usb-image/sb-11-settings-key-enrolled.png)
![Safe graphics under Secure Boot](usb-image/sb-21-safe-launcher.png)
![Settings at phone width in the VM](usb-image/sb-32-phone-settings.png)
![tampered UKI refused](usb-image/sb-41-tampered-refused.png)
![unsigned image with Secure Boot off](usb-image/sb-61-unsigned-sb-off-launcher.png)
![the enrol steps in Settings](usb-image/sb-71-settings-key-not-enrolled.png)
![the enrol steps at phone width](usb-image/sb-settings-not-enrolled-390x844.png)
![Settings over the System tab at phone width](usb-image/sb-settings-over-system-390x844.png)

**With the real key (#1702).** Built on 1 Dec 2026 with the release key `CN=Bench Suite Secure Boot` (SHA256 `62:BE:C7:B4:EE:68:AE:A7:3C:FB:C8:A1:2F:71:A4:A2:7B:2C:F8:4E:46:F9:2D:83:15:84:0E:DE:4A:2F:0A:A5`, SHA1 `3F:20:D4:06:7B:A7:2D:82:DD:00:90:B9:AD:03:90:03:EB:99:9A:5C`, the one MokManager's View key 0 shows). `usb/sb-check.sh` passed all seven boots with that certificate enrolled through MokManager (first frame 6.1 s after enrolment, the kernel loads `Bench Suite Secure Boot: 4a75da2c...` from MokListRT), and `usb/qemu-check.sh` passed both entries (7.7 s default, 9.1 s safe). The image was written to a 16 GB test stick in place: new ESP and root, the old `BENCH_DATA` shrunk by 3,936 sectors with `resize2fs` to fit the larger root, and its 466 files read back with the same SHA256.

**Hand checks on real hardware.** One photo per step.

1. A PC with Secure Boot on and Microsoft's third party CA allowed (most desktops and laptops): the blue "Verification failed" box, then MokManager. Enrol from disk as in section 7; after Reboot the launcher comes up and Settings says "Secure Boot: on, key enrolled". Unplug and boot again: no blue screen.
2. The same PC, "Safe graphics": boots with Secure Boot on.
3. An NVIDIA PC, Turing or newer, Secure Boot on, key enrolled, default entry: the graphics line shows `nvidia=loaded drm=nvidia` and `nvidia-smi` lists the card (the signed modules load under lockdown on real hardware).
4. A PC whose firmware does not allow the third party CA (a "Secured core" laptop): note the firmware's message, then confirm turning on "Allow Microsoft 3rd party UEFI CA" (or Secure Boot off) lets the stick boot.
5. A PC that already has other MOK keys (Ubuntu with DKMS, for example): enrolling ours keeps theirs, and that system still boots.

## 16. Network (#1668)

The stick bundles NetworkManager's own tools and has no network page of its own. `network-manager` with `wpasupplicant`, `wireless-regdb`, `rfkill` and `iw` runs as a system service. `nm-applet --indicator` starts from the labwc autostart and sits in waybar's `tray` module at the right of the taskbar, where it replaces the old `network` text module. Left click opens the applet menu (available networks, hidden network, Edit Connections, which is `nm-connection-editor`). `nmtui` works in the terminal. The Wi-Fi firmware packages are `firmware-iwlwifi`, `firmware-realtek`, `firmware-atheros`, `firmware-mediatek` and `firmware-misc-nonfree`. `lxpolkit` is the polkit agent for any prompt the rule below does not cover.

**Persistence.** `/etc/NetworkManager/system-connections` is the bind mount of `BENCH_DATA` from section 5. `NetworkManager.service` has a drop-in (`usb/rootfs/usr/lib/systemd/system/NetworkManager.service.d/10-bench.conf`) that requires that mount, so saved networks are read at start.

**Polkit.** `/etc/polkit-1/rules.d/50-bench-network.rules` answers yes to every `org.freedesktop.NetworkManager.*` action for `bench`, so joining, editing and deleting connections never asks for a password.

**Launcher.** Image mode only (`seed()` is set): a thread runs `nmcli -t -f STATE,CONNECTIVITY general` every 2 seconds (`src/image.rs`, `Network`). When NetworkManager reports disconnected or local only, the header shows `offline: click the network icon in the taskbar` in amber in place of the resolver error. When connectivity returns and the last update check failed, `Hub::retry_when_online` runs the check again. Other builds never start the thread and are unchanged. Unit tests: `nmcli_connectivity_words_map_to_states` and `offline_on_the_stick_says_where_the_network_icon_is` (which also checks the header fits at 1280 wide).

**QEMU checks**, 2 Dec 2026, `usb/network-check.sh IMAGE OUTDIR user|none|wifi`, KVM, driven only by QMP mouse and keys:

| Mode | Result |
|---|---|
| `-nic user` | tray icon shows a wired network, serial shows `bench-suite: network Full`, the update check succeeds and the suite offers 0.10.0 |
| no NIC | tray icon shows disconnected, header reads the offline text, serial shows `network None` |
| Wi-Fi | `mac80211_hwsim radios=2`; `usb/network-guest.sh`, put on the data partition by the check and started through an SMBIOS credential, runs hostapd (WPA2, SSID `BenchTest`, a passphrase made up by the check) on wlan1 with a busybox DHCP server. Nothing of it is in the image. Clicking the tray icon, Available networks, BenchTest, typing the passphrase and Enter joins; `bench-suite: network Full` follows. After a reboot the saved `BenchTest.nmconnection` reconnects with no input |

The hostapd binary comes from `apt-get download hostapd` on the host (`HOSTAPD=path`). The guest script stops NetworkManager while hwsim loads and sets the regulatory domain to US, otherwise wpa_supplicant rejects every scan on the world domain.

![online](usb-image/network-user-01-launcher-online.png)
![offline](usb-image/network-none-01-launcher-offline.png)
![tray menu](usb-image/network-wifi-02-tray-menu.png)
![available networks](usb-image/network-wifi-03-available-networks.png)
![password prompt](usb-image/network-wifi-04-after-click.png)
![joined](usb-image/network-wifi-06-joined.png)
![after reboot](usb-image/network-wifi-07-after-reboot.png)

**Hand check on a real laptop** (hardware, not done here): boot the stick on a laptop with Intel, Realtek, Atheros or MediaTek Wi-Fi, no cable. The header must say to click the network icon. Click the tray icon, pick the home network, type the password, and see the header go back to the update check. Reboot and check it joins by itself. Then plug in a cable and check Ethernet comes up with no click. Note the Wi-Fi chip if it does not show up (the firmware list is the first suspect).

## 17. Hardware (#1657)

**In the image.** `bluez` (bluetoothd, enabled; it starts when `btusb` registers an adapter), `pipewire`, `pipewire-pulse`, `pipewire-alsa` and `wireplumber` (the user sockets are enabled globally for `bench`), `firmware-sof-signed`, `librtlsdr0`, `libhackrf0`, `libairspy0` and `limesuite-udev` (for their rules), `kmod`, `acl`. NetworkManager, rfkill and the Wi-Fi firmware are section 16.

**Kernel modules.** `usb/rootfs/etc/modules-load.d/bench-hardware.conf` loads `ftdi_sio ch341 cp210x cdc_acm pl2303 usbtmc uvcvideo btusb` at boot. `hidraw` and `usbhid` are built into the Debian kernel.

| Module | For | Source |
|---|---|---|
| `ftdi_sio`, `ch341`, `cp210x`, `pl2303`, `cdc_acm` | printfarm, cycler, battery-control, testbench, NanoVNA, Jade | Debian `linux-image-amd64`, `bench-hardware.conf` |
| `usbtmc` | Rigol, Siglent, Keysight scopes | same |
| `uvcvideo` | UVC thermal cameras | same |
| `btusb` | Bluetooth adapters | same |
| `hidraw` (built in) | Trezor, Coldcard | same |

**Rules in `usb/udev/`**, copied to `/usr/lib/udev/rules.d/` by `usb/build.sh`. All tag `uaccess`.

| File | Source | Devices |
|---|---|---|
| `99-radio-tool.rules` | copy of radio_tool `rust/udev/99-radio-tool.rules` | 0483:df11, 15a2:0073, 045b:0025 |
| `60-testbench-hantek.rules` | copy of testbench `packaging/linux/60-testbench-hantek.rules` | 049f:505a |
| `70-bench-sdr.rules` | written here | adds `uaccess` to everything Debian's RTL-SDR, HackRF and Airspy rules mark `ID_SOFTWARE_RADIO`, and to the LimeSDR ids of `64-limesuite.rules` (04b4:8613, 04b4:00f1, 0403:601f, 1d50:6108) |
| `70-bench-serial.rules` | written here | every `SUBSYSTEM=="tty", SUBSYSTEMS=="usb"`; NanoVNA 0483:5740 |
| `70-bench-usbtmc.rules` | written here | `usbtmc*`, and vendors 1ab1 (Rigol), f4ec (Siglent), 0957 (Keysight) |
| `70-bench-wallets.rules` | written here | Jade 10c4:ea60, 1a86:55d4, 303a:4001; Trezor 534c:0001, 1209:53c0, 1209:53c1 (usb and hidraw); Coldcard d13e:cc10 (usb and hidraw) |
| `60-librtlsdr0.rules`, `60-libhackrf0.rules`, `60-libairspy0.rules`, `64-limesuite.rules` | Debian packages, as installed | RTL-SDR, HackRF, Airspy, LimeSDR |
| `/etc/modprobe.d/blacklist-rtl.conf` | written here | `dvb_usb_rtl28xxu`, `rtl2832`, `rtl2830`, `r820t` |

The Debian rules grant `plugdev` or mode 0666; the session user is not in `plugdev`, so `70-bench-sdr.rules` adds the tag the others lack. The two tool rules keep their `MODE` and `GROUP` lines.

**Checks.** `usb/udev-check.sh` needs no image: `udevadm verify` on the directory, and a grep that every id above has a `uaccess` line. `usb/hardware-check.sh IMAGE OUTDIR` boots the image under QEMU with `-audiodev none` plus `intel-hda` and `hda-duplex`, a `usb-serial` device (0403:6001, always plugged, no host passthrough) and no NIC, runs `usb/hardware-guest.sh` through a systemd credential, and reads the serial console. Run on 2 Dec 2026 with KVM, it passes when:

- `bluetoothd` runs and owns `org.bluez` on the system bus (started by hand in the guest, since a VM has no adapter, and `bluetooth.service` is enabled); NetworkManager, `pipewire`, `wireplumber` and `pipewire-pulse` run for `bench`;
- `pw-cli ls Node` as `bench` shows `alsa_output.pci-0000_00_03.0.analog-stereo` with `media.class = "Audio/Sink"`;
- every module in the table resolves, `hidraw` is registered, `modprobe -c` shows the RTL blacklist;
- `/dev/ttyUSB0` appears with `CURRENT_TAGS` containing `uaccess`, an ACL `user:bench:rw-`, and `bench` opens it with no group;
- `udevadm verify` on the installed rules reports 0 failures.

CI runs both in the `usb-image` job. Screendump: ![session](usb-image/hardware-01-session.png)

**Per tool rules.** waveshark, coldbench, cycler, printfarm and battery-control ship none. Filing into those repos was refused for this worker, so the five requests are written out in #1762. Until they land the image carries the rules above.

**Hand check on real hardware** (not done here, QEMU USB passthrough is off limits without the user's say). Boot the stick, then in a foot terminal:

1. RTL-SDR: plug it in, `getfacl` on its `/dev/bus/usb/*/*` node lists `user:bench`, `lsmod | grep dvb_usb_rtl28xxu` prints nothing, waveshark shows samples.
2. CH340 adapter (1a86:7523): `getfacl /dev/ttyUSB0` lists `user:bench:rw-`, `printf x > /dev/ttyUSB0` works with no sudo. Repeat with an FTDI, a CP210x and a Marlin board on `ttyACM0`.
3. Jade, Trezor (usb and hidraw), Coldcard: coldbench sees each with no permission error.
4. A Rigol, Siglent or Keysight scope shows `/dev/usbtmc0` with the ACL and testbench connects. Same for the Hantek DSO5102P.
5. NanoVNA: `/dev/ttyACM0` with the ACL, antenna-toolbox connects.
6. BLE BMS: `bluetoothctl list` shows the adapter, `rfkill list` shows no block, battery-control finds the BMS.
7. Audio: `wpctl status` lists the laptop's sink and `speaker-test -c2` is heard. On an Intel laptop with no sink, note the chip: `firmware-sof-signed` is the first suspect.
8. A TYT radio in DFU mode: radio_tool lists it with no sudo.

Note the laptop model and anything that fails.
