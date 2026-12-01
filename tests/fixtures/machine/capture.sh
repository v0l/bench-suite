#!/usr/bin/env bash
# Records the files the System tab reads on Linux into OUTDIR, keeping their paths. Sysfs links
# are written to OUTDIR/links as "path target" lines, so the fixture checks out on any OS.
#   tests/fixtures/machine/capture.sh OUTDIR
set -u
out=$1
mkdir -p "$out"
keep() {
    for f in "$@"; do
        [ -r "$f" ] || continue
        mkdir -p "$out/$(dirname "${f#/}")"
        cat "$f" >"$out/${f#/}" 2>/dev/null || rm -f "$out/${f#/}"
    done
}
: >"$out/links"
link() { [ -e "$1" ] && echo "$1 $(readlink -f "$1")" >>"$out/links"; }
keep /proc/cpuinfo /proc/meminfo /proc/swaps /proc/loadavg /proc/cmdline /proc/net/wireless
grep '^/dev/' /proc/mounts >"$out/proc/mounts"
mkdir -p "$out/proc"
head -n1 /proc/stat >"$out/proc/stat"
keep /sys/devices/system/cpu/cpu0/cpufreq/cpuinfo_max_freq /sys/devices/system/cpu/cpu0/cpufreq/base_frequency
for n in /sys/class/net/*; do
    case ${n##*/} in veth* | br-* | docker* | virbr*) continue ;; esac
    keep "$n/operstate" "$n/speed"
    link "$n/device"
    [ -d "$n/wireless" ] && mkdir -p "$out/${n#/}/wireless"
done
for b in /sys/block/*; do
    keep "$b/size" "$b/removable" "$b/device/model" "$b/device/vendor" "$b/disksize" "$b/mm_stat"
    link "$b/device"
done
if command -v ip >/dev/null; then
    ip -o addr | awk '$2 !~ /^(veth|br-|docker|virbr)/' >"$out/ip-addr"
fi
if command -v nmcli >/dev/null; then
    nmcli -t -f ACTIVE,SSID,SIGNAL,DEVICE device wifi list --rescan no >"$out/nmcli" 2>/dev/null
fi
