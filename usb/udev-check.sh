#!/usr/bin/env bash
# Static check of usb/udev: udevadm verify, plus every device the plan lists must be matched by a
# rule line that tags it uaccess. Needs no image and no hardware.
#
#   usb/udev-check.sh
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
rules=$here/udev
fail=0
sbin() { PATH=/usr/sbin:/sbin:$PATH "$@"; }

sbin udevadm verify --no-style "$rules"/*.rules || fail=1

matched() {
    local vid=$1 pid=$2 sub=$3
    grep -h 'uaccess' "$rules"/*.rules | grep -i "idVendor}==\"$vid\"" | grep -i "idProduct}==\"$pid\"" |
        grep -q "SUBSYSTEM==\"$sub\""
}
need() {
    if ! matched "$@"; then echo "no uaccess rule for $*" >&2; fail=1; fi
}
for id in 0483:df11 15a2:0073 045b:0025 049f:505a 10c4:ea60 1a86:55d4 303a:4001 534c:0001 1209:53c0 1209:53c1 d13e:cc10 0483:5740; do
    need "${id%:*}" "${id#*:}" usb
done
for id in 534c:0001 1209:53c0 1209:53c1 d13e:cc10; do
    need "${id%:*}" "${id#*:}" hidraw
done
grep -q '^SUBSYSTEM=="tty", SUBSYSTEMS=="usb", TAG+="uaccess"' "$rules/70-bench-serial.rules" || { echo "no tty rule" >&2; fail=1; }
grep -q 'KERNEL=="usbtmc\*".*uaccess' "$rules/70-bench-usbtmc.rules" || { echo "no usbtmc rule" >&2; fail=1; }
for vid in 1ab1 f4ec 0957; do
    grep -qi "idVendor}==\"$vid\".*uaccess" "$rules/70-bench-usbtmc.rules" || { echo "no usbtmc rule for $vid" >&2; fail=1; }
done
grep -q 'ID_SOFTWARE_RADIO}=="1".*uaccess' "$rules/70-bench-sdr.rules" || { echo "no SDR rule" >&2; fail=1; }
grep -q '^blacklist dvb_usb_rtl28xxu' "$here/rootfs/etc/modprobe.d/blacklist-rtl.conf" || { echo "no rtl blacklist" >&2; fail=1; }
[ $fail = 0 ] || exit 1
echo "udev rules ok"
