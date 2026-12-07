# Release audit, 7 December 2026

Rule: release when there is a user visible change or fix since the tag, CI is green and the changelog says so. Docs and test only commits do not count. The bump size follows the changelog.

CI state is the latest run on the default branch. "Release workflow" says how a release is cut: every app cuts it with a pushed `v*` tag. A manual run of the workflow builds without publishing, because the `release` job only runs on a tag.

| App | Repo | Latest tag | Commits since | CI | Verdict | Next | Blocks it |
|---|---|---|---|---|---|---|---|
| agentbench | agentbench | v0.11.0 | 210 | red, 4 Windows server tests | blocked | 0.12.0 | Red CI; changelog Unreleased lists one item for 210 commits |
| inference-bench | inference-bench | v0.3.0 | 383 | red, lint (rustfmt) | blocked | 0.4.0 | Red CI; changelog Unreleased empty |
| mailbench | mailbench | v0.1.0 | 22 | red, linux job (rustfmt) | blocked | 0.2.0 | Red CI; changelog Unreleased empty |
| waveshark | super-radio | v0.5.5 | 10 | `ci` green, `build` red on macOS link | blocked | 0.6.0 | macOS ffmpeg link failure in the release workflow |
| radio_tool | radio_tool | v0.6.0 | 9 | green | releasable | 0.6.1 | none |
| ngrind | ngrind | v0.2.0 | 3 | red, web job (wasm) | blocked | 0.2.1 | Red CI; changelog Unreleased empty |
| coldbench | wallet | v0.3.0 | 3 | no push CI; last release run green | releasable | 0.3.1 | none; changelog heading lacks brackets |
| battery-control | battery-control | v0.2.0 | 2 | green | releasable | 0.2.1 | none; changelog Unreleased is empty and needs the entry |
| vehiclebench | diagbench | v0.1.0 | 1 | red, vcan test | blocked | 0.2.0 | Red CI; tag v0.1.0 is not an ancestor of main |
| tvbench | tvbench | none | all | red, Linux, macOS and Windows | not releasable | 0.1.0 | Red CI, no changelog, no release workflow |
| hwmedia | hwmedia | none | all | red, never green on GitHub | not releasable | 0.1.0 | Hardware tests on hosted runners, no changelog, no release workflow |
| buggy-guard | buggy-guard | none | all | none | not releasable | none | No CI, no release workflow, no changelog, uncommitted work |
| bench-suite | bench-suite | v0.10.1 | 0 | green | up to date | none | none |
| gcad | gcad | v0.9.0 | 0 | green | up to date | none | none |
| agentee | agentee | v0.5.0 | 0 | none run | up to date | none | none |
| printfarm | printfarm | v0.2.3 | 0 | none run | up to date | none | none |
| antenna-toolbox | antenna-toolbox | v0.2.3 | 0 | none run | up to date | none | none |
| thermview | thermview | v0.1.4 | 0 | green | up to date | none | none |
| cycler | cycler | v0.2.2 | 0 | none run | up to date | none | none |
| calcbench | calcbench | v0.1.0 | 0 | green | up to date | none | none |
| inverterbench | inverter-config | v0.1.0 | 0 | none run | up to date | none | none |
| cambench | cambench | v0.1.0 | 0 | green | up to date | none | none |
| testbench | testbench | v0.1.5 | 0 | green | up to date | none | none |

## What a user would notice since the tag

- agentbench: cluster nodes, rewind a session to an earlier message, a loop guard for repeated tool calls, the command proxy, a copy button on files, a waiting for GPU label, a per host worker memory cap, an https server with a pinned certificate, the triage panel removed.
- inference-bench: Metal backend, Qwen4 support, kirlang statements, many performance passes.
- mailbench: opt in Nostr avatars, an encrypted MCP audit log, mail controlled URL fetches limited to public addresses, OAuth refresh serialised across forks, rejected sends kept as failed with edit, retry and discard.
- waveshark: speech through the inference-bench engine (candle removed), udev rules and an RTL-SDR driver blacklist in the packages, a crash fix for machines without an NVIDIA driver.
- radio_tool: Yaesu FT-70D flashed on a real radio, whole packet USB reads, a corrected H8SX sum check (no false error on short flashes).
- ngrind: the native window uses wgpu and checks at startup that it draws.
- coldbench: udev rules for Jade, Coldcard and Trezor in the deb and the Linux tarball.
- battery-control: udev rules and a deb package.
- vehiclebench: an MCP server (only on an unreleased main that does not descend from the tag).

## How each release is cut

All repos use a `release.yml` on `push` of tags `v*` with a `release` job gated on a tag ref. The check step compares the tag to the Cargo version and requires a `## [x.y.z]` changelog section.

- Dry run with a tag input: battery-control, agentbench, inference-bench, cycler, calcbench, mailbench, diagbench, cambench.
- Plain `workflow_dispatch` (builds on the branch, publishes nothing): radio_tool, coldbench, ngrind, waveshark.
- Version places: Cargo.toml and Cargo.lock; radio_tool keeps it in `rust/Cargo.toml`; battery-control also derives Android versionName and the Info.plist files from Cargo and has an Android versionCode in `crates/ui/packaging/android/build.sh`.

## Why CI is red

One cause each, to file in the app's own project (the audit session could not file them, so the text is here and in the report).

1. agentbench: four server tests fail on the Windows job. `cluster_tests::a_node_pairs_sends_readings_and_is_cut_off_when_revoked` (left empty, right `["temp","target"]`), `guards::tests::the_trust_rules_are_seeded_into_an_existing_file_once_in_the_stores_own_temp_dir` (temp file reported as the real guards file), `git::tests::a_leftover_worktree_is_recreated_when_clean_and_merged_reused_with_commits_and_refused_when_dirty` (worktree path exists), `raw_rows_guard::server_code_reads_user_and_assistant_rows_through_shown` (autopilot.rs and runner.rs read raw rows). Real failures on master. Clippy passes.
2. inference-bench: the lint job fails on `cargo fmt --check` in `kir` and `specrt`. A formatter run fixes it. Build, clippy and appliance jobs pass.
3. mailbench: the linux job fails on `cargo fmt --check` in `src/kit.rs`. A formatter run fixes it. Build, Android and tests pass.
4. waveshark: the `build` workflow macOS job fails at link, `library 'avutil' not found`, because the cached build points at a removed Homebrew ffmpeg 9.0.2_1 while the runner now has 9.1. An external break like the lumina one. `ci` is green.
5. ngrind: the `web` job fails building `gix-sec` for wasm (`cannot find unix in os`). Native jobs pass. Red since 16 November.
6. vehiclebench: the vcan test `uds_over_vcan_end_to_end` fails on `supported DTCs (4)`. Green until 4 December 12:18, red since. Real failure.
7. tvbench: Linux misses glib for clippy, macOS fails in `audiopus_sys` because CMake 4 rejects its old minimum version, Windows cannot import `lumina_video_core::gpu_video` (configured out). Three causes.
8. hwmedia: Windows and macOS conformance tests need an encoder and ProRes hardware that hosted runners lack. The workflow has never been green on the public repo.
9. coldbench: no CI on push. Its release run on 16 November failed once on the macOS test job and passed on the rerun, so v0.3.0 published fully (five archives with checksums). It has no source archive asset yet, added later and untested on a tag.

## Catalogue behind the latest releases

`src/catalog.rs` holds asset naming, not versions: every tool's tag is read from its latest release at run time. All 20 asset name patterns match the published assets today. The pinned versions are in `usb/tools.lock` (read by the USB image build), and only one line is behind: bench-suite is pinned at v0.9.1 while v0.10.1 is out. After any release above, `usb/pin.sh` refreshes the lock.

## Prepared releases

Nothing is tagged, pushed or published. Branches are local worktrees.

| App | Branch | Worktree | Version | Gates run |
|---|---|---|---|---|
| radio_tool | `release-0.6.1` (2 commits) | `/mnt/data/tmp/rel-radio_tool` | 0.6.1 | Linux x86_64: release build with `--locked`, `cargo test --workspace` all pass, changelog notes extract; macOS arm64 on the Mac: release build, `.app` with Info.plist 0.6.1, ad hoc codesign, `.dmg`; Windows x86_64 on the Windows box: release build, `radio_tool.exe --version` prints 0.6.1 (the `.msi` step was not run, wix is not installed there) |
| battery-control | `release-0.2.1` (1 commit) | `/mnt/data/tmp/rel-battery-control` | 0.2.1 | Linux x86_64: release build with `--locked`, `.deb` built with Version 0.2.1 and the udev rules inside, `test-rules.sh` ok, `cargo test --workspace` all pass, changelog notes extract. The Android versionCode and the Info.plist values derive from Cargo (0.2.1 gives code 201 and the plists take the version by substitution), so no other file needed a bump. The Android, macOS and Windows jobs were not run locally. |
| bench-suite USB lock | `refresh-tools-lock` (1 commit) | `/mnt/data/tmp/rel-tools-lock` | none | `usb/pin.sh` ran against GitHub; only the bench-suite line changed, v0.9.1 to v0.10.1 |

Not prepared: coldbench (its own issue fixes CI and changelog headings first, then prepares 0.3.1). After radio_tool and battery-control are tagged, run `usb/pin.sh` again so the lock picks up 0.6.1 and 0.2.1.

## After the releases are cut

The website sync (`bun run sync` in benchsuite-site) must be rerun so the site reads the new releases.
