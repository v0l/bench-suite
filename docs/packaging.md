# Packaging

Every tool is meant to ship a `.deb` to apt.v0l.io and a `<name>-bin` package to the AUR from its own release workflow, with `v0l/apt-publish@v1` and `v0l/aur-publish@v1`. Status was read from the apt index (amd64) and the AUR RPC.

| tool | apt package | AUR package | GitHub repo | apt | AUR |
|---|---|---|---|---|---|
| agentbench | agentbench | agentbench-bin | v0l/agentbench | published | not published |
| battery-control | battery-control | battery-control-bin | v0l/battery-control | published | not published |
| calcbench | calcbench | calcbench-bin | v0l/calcbench | published | not published |
| coldbench | coldbench | coldbench-bin | v0l/coldbench | not published | not published |
| cycler | cycler | cycler-bin | v0l/cycler | published | not published |
| antenna-toolbox | antenna-toolbox | antenna-toolbox-bin | v0l/antenna-toolbox | published | not published |
| inference-bench | inference-bench | inference-bench-bin | v0l/inference-bench | published | not published |
| inverterbench | inverterbench | inverterbench-bin | v0l/inverterbench | published | not published |
| mailbench | mailbench | mailbench-bin | v0l/mailbench | published | not published |
| ngrind | ngrind | ngrind-bin | v0l/ngrind | not published | not published |
| radio-tool | radio-tool | radio-tool-bin | v0l/radio_tool | not published | not published |
| thermview | thermview | thermview-bin | v0l/thermview | not published | not published |
| printfarm | printfarm | printfarm-bin | v0l/printfarm | not published | not published |
| tunebench | tunebench | tunebench-bin | v0l/tunebench | not published | not published |
| tvbench | tvbench | tvbench-bin | v0l/tvbench | not published | not published |
| vehiclebench | vehiclebench | vehiclebench-bin | v0l/vehiclebench | published | not published |
| waveshark | waveshark | waveshark-bin | v0l/waveshark | published | not published |
| gcad | gcad | gcad-bin | v0l/gcad | not published | not published |
| agentee | agentee | agentee-bin | v0l/agentee | not published | not published |
| haze (pingwatch) | haze | haze-bin | v0l/haze | not published | not published |
| kids-free-games | kids-free-games | kids-free-games-bin | v0l/kids-free-games | not published | not published |
| bench-suite | bench-suite | bench-suite-bin | v0l/bench-suite | not published | not published |

Every tool has its apt API user, and `APT_API_USER`, `APT_API_PASSWORD` and `AUR_SSH_KEY` are set on every repo. The AUR package is created by the first push of each release. A tool's apt column turns to `published` when its package is in `https://apt.v0l.io/dists/stable/main/binary-amd64/Packages`, and its AUR column when `https://aur.archlinux.org/rpc/v5/info?arg[]=<name>` returns a result count of 1.

To check the two status columns against the live repos (needs the network), run `scripts/check-packaging-table.sh` from the repo root. It reads both apt architectures and the AUR RPC, prints every row that differs and exits 1 if any does. CI runs it as a non-blocking job.
