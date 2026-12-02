#!/usr/bin/env bash
# Boots the USB image under OVMF with QEMU and checks the network story with the mouse alone:
#   usb/network-check.sh IMAGE OUTDIR user    -nic user: the tray shows connected, the launcher says online
#   usb/network-check.sh IMAGE OUTDIR none    no NIC: the launcher header says to click the network icon
#   usb/network-check.sh IMAGE OUTDIR wifi    mac80211_hwsim and hostapd made by this check, joined through
#                                             nm-applet, then a reboot to see the saved network reconnect
# Never opens a window: QEMU runs with -display none and is driven over QMP.
set -euo pipefail
image=$(realpath "$1")
out=$(realpath -m "$2")
mode=${3:?mode: user, none or wifi}
here=$(cd "$(dirname "$0")" && pwd)
port=${QMP_PORT:-4488}
serial=$out/$mode-serial.log
mkdir -p "$out"
sbin() { PATH=/usr/sbin:/sbin:$PATH "$@"; }
say() { printf '[%(%H:%M:%S)T] %s\n' -1 "$*"; }
drive() { QMP_PORT=$port SERIAL=$serial "$here/disks-qmp.sh" "$@"; }
at() { drive click "$1" "$2"; }
shot() { drive shot "$out/$mode-$1.png"; say "screendump $out/$mode-$1.png"; }
trap 'kill $qemu 2>/dev/null || true' EXIT

accel=(-accel kvm -cpu host)
[ -w /dev/kvm ] || accel=(-accel tcg -cpu max)

stage() {
    local stick=$out/$mode-stick.img start size
    rm -f "$stick"
    truncate -s 16G "$stick"
    dd if="$image" of="$stick" bs=4M conv=notrunc,sparse status=none
    cp /usr/share/OVMF/OVMF_VARS_4M.fd "$out/vars.fd"
    [ "$mode" = wifi ] || return 0
    read -r start size < <(sbin sfdisk -d "$stick" | awk -v d="${stick}3" '$1 == d { gsub(",", "", $4); gsub(",", "", $6); print $4, $6 }')
    dd if="$stick" of="$out/data.img" bs=512 skip="$start" count="$size" status=none
    local ap=${HOSTAPD:?HOSTAPD must be the path of a hostapd binary}
    sbin debugfs -w -R "mkdir home/netcheck" "$out/data.img" >/dev/null
    sbin debugfs -w -R "write $ap home/netcheck/hostapd" "$out/data.img" >/dev/null
    sbin debugfs -w -R "write $(command -v busybox) home/netcheck/busybox" "$out/data.img" >/dev/null
    sbin debugfs -w -R "write $here/network-guest.sh home/netcheck/guest.sh" "$out/data.img" >/dev/null
    dd if="$out/data.img" of="$stick" bs=512 seek="$start" conv=notrunc status=none
    rm -f "$out/data.img"
}

credentials() {
    [ "$mode" = wifi ] || return 0
    local unit dropin
    unit=$(printf '[Unit]\nAfter=NetworkManager.service home-bench.mount\nRequiresMountsFor=/var/lib/bench\n[Service]\nExecStart=/bin/sh /var/lib/bench/home/netcheck/guest.sh all\n' | base64 -w0)
    dropin=$(printf '[Unit]\nWants=bench-net.service\n' | base64 -w0)
    printf '%s\n' -smbios "type=11,value=io.systemd.credential.binary:systemd.extra-unit.bench-net.service=$unit" \
        -smbios "type=11,value=io.systemd.credential.binary:systemd.unit-dropin.multi-user.target=$dropin"
}

boot() {
    local nic=(-nic none) creds=()
    [ "$mode" = user ] && nic=(-nic user,model=virtio-net-pci)
    mapfile -t creds < <(credentials)
    : >"$serial"
    qemu-system-x86_64 "${accel[@]}" -m 4096 -smp 4 -machine q35 \
        -drive if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd \
        -drive if=pflash,format=raw,file="$out/vars.fd" \
        -drive if=virtio,format=raw,file="$out/$mode-stick.img" \
        -device virtio-vga,xres=1280,yres=800 -device qemu-xhci -device usb-tablet -device usb-kbd \
        "${nic[@]}" "${creds[@]}" -display none -serial file:"$serial" \
        -qmp tcp:127.0.0.1:$port,server=on,wait=off &
    qemu=$!
    drive wait "bench-suite: first frame" 240
    sleep 10
}

stop() {
    drive powerdown || true
    wait $qemu 2>/dev/null || true
}

stage
say "boot, mode $mode"
boot
case $mode in
    user)
        drive wait "bench-suite: network Full" 90
        sleep 5
        shot 01-launcher-online
        ;;
    none)
        drive wait "bench-suite: network None" 90
        sleep 5
        shot 01-launcher-offline
        ;;
    wifi)
        drive wait "bench-net: scan" 120
        sleep 5
        shot 01-before-join
        at 1130 781
        sleep 3
        shot 02-tray-menu
        at 923 463
        sleep 2
        sleep 6
        shot 03-available-networks
        drive click 760 463
        sleep 3
        shot 04-after-click
        ;;
esac
[ "$mode" = wifi ] || { stop; say "done"; exit 0; }

at 660 417
drive type benchtest123
sleep 1
shot 05-password
drive key ret
drive wait "bench-suite: network Full" 60 || { shot 06-join-failed; say "join failed"; exit 1; }
sleep 8
shot 06-joined
stop
say "rebooting to check the saved network"
boot
drive wait "bench-suite: network Full" 90 || { shot 07-reboot-offline; say "did not reconnect after reboot"; exit 1; }
sleep 5
shot 07-after-reboot
stop
say "wifi check passed"
