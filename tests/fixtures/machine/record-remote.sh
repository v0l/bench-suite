#!/usr/bin/env bash
# Records what the System tab runs on macOS or Windows, over ssh, into OUTDIR.
#   tests/fixtures/machine/record-remote.sh mac|win HOST OUTDIR
set -eu
os=$1 host=$2 out=$3
mkdir -p "$out"
case $os in
    mac)
        ssh "$host" sysctl -i machdep.cpu.brand_string hw.physicalcpu hw.logicalcpu hw.memsize hw.cpufrequency_max \
            hw.optional.arm.FEAT_BF16 hw.optional.arm.FEAT_I8MM hw.optional.arm.FEAT_SME \
            hw.optional.avx2_0 hw.optional.avx512f vm.swapusage vm.loadavg >"$out/sysctl"
        ssh "$host" vm_stat >"$out/vm_stat"
        ssh "$host" ifconfig >"$out/ifconfig"
        ssh "$host" diskutil info -all >"$out/diskutil"
        ssh "$host" networksetup -listallhardwareports >"$out/networksetup"
        ;;
    win)
        ssh "$host" powershell -NoProfile -Command - <"$(dirname "$0")/../../../src/machine/windows.ps1" >"$out/powershell"
        ;;
esac
