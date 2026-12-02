#!/usr/bin/env bash
# Boots the USB image under OVMF with QEMU, with an emulated Intel HDA codec (no host audio), a
# USB serial adapter (QEMU's usb-serial, 0403:6001) and nothing passed through from the host, then
# runs usb/hardware-guest.sh inside through a systemd credential and checks what it prints on the
# serial console. Never opens a window.
#
#   usb/hardware-check.sh IMAGE OUTDIR
set -euo pipefail
image=$(realpath "$1")
out=$(realpath -m "$2")
here=$(cd "$(dirname "$0")" && pwd)
port=${QMP_PORT:-4499}
serial=$out/hardware-serial.log
mkdir -p "$out"
sbin() { PATH=/usr/sbin:/sbin:$PATH "$@"; }
say() { printf '[%(%H:%M:%S)T] %s\n' -1 "$*"; }
drive() { QMP_PORT=$port SERIAL=$serial "$here/disks-qmp.sh" "$@"; }
trap 'kill $qemu 2>/dev/null || true' EXIT

accel=(-accel kvm -cpu host)
[ -w /dev/kvm ] || accel=(-accel tcg -cpu max)

stick=$out/hardware-stick.img
rm -f "$stick" "$out/data.img"
truncate -s 16G "$stick"
dd if="$image" of="$stick" bs=4M conv=notrunc,sparse status=none
cp /usr/share/OVMF/OVMF_VARS_4M.fd "$out/vars.fd"
read -r start size < <(sbin sfdisk -d "$stick" | awk -v d="${stick}3" '$1 == d { gsub(",", "", $4); gsub(",", "", $6); print $4, $6 }')
dd if="$stick" of="$out/data.img" bs=512 skip="$start" count="$size" status=none
sbin debugfs -w -R "mkdir home/hwcheck" "$out/data.img" >/dev/null
sbin debugfs -w -R "write $here/hardware-guest.sh home/hwcheck/guest.sh" "$out/data.img" >/dev/null
dd if="$out/data.img" of="$stick" bs=512 seek="$start" conv=notrunc status=none
rm -f "$out/data.img"

unit=$(printf '[Unit]\nAfter=home-bench.mount\nRequiresMountsFor=/var/lib/bench\n[Service]\nExecStart=/bin/sh /var/lib/bench/home/hwcheck/guest.sh\n' | base64 -w0)
dropin=$(printf '[Unit]\nWants=bench-hw.service\n' | base64 -w0)

: >"$serial"
say "boot"
qemu-system-x86_64 "${accel[@]}" -m 4096 -smp 4 -machine q35 \
    -drive if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd \
    -drive if=pflash,format=raw,file="$out/vars.fd" \
    -drive if=virtio,format=raw,file="$stick" \
    -device virtio-vga,xres=1280,yres=800 -device qemu-xhci,id=xhci -device usb-tablet -device usb-kbd \
    -audiodev none,id=nosound -device intel-hda -device hda-duplex,audiodev=nosound \
    -chardev null,id=serialnull -device usb-serial,bus=xhci.0,chardev=serialnull,always-plugged=on \
    -nic none -smbios "type=11,value=io.systemd.credential.binary:systemd.extra-unit.bench-hw.service=$unit" \
    -smbios "type=11,value=io.systemd.credential.binary:systemd.unit-dropin.multi-user.target=$dropin" \
    -display none -serial file:"$serial" \
    -qmp tcp:127.0.0.1:$port,server=on,wait=off &
qemu=$!
drive wait "bench-hw: done" 360
drive shot "$out/hardware-session.png" || true
drive powerdown || true
wait $qemu 2>/dev/null || true
grep 'bench-hw:' "$serial" | tr -d '\r' >"$out/hardware-report.txt"
cat "$out/hardware-report.txt"

fail=0
want() {
    if grep -q -- "$1" "$out/hardware-report.txt"; then say "ok: $1"; else say "FAIL: $1"; fail=1; fi
}
want 'bluetooth enabled enabled'
want 'bluetoothd on dbus [1-9]'
want 'service NetworkManager active'
want 'process bluetoothd [1-9]'
want 'process NetworkManager [1-9]'
want 'process pipewire [1-9]'
want 'process wireplumber [1-9]'
want 'process pipewire-pulse [1-9]'
want 'sinks [1-9]'
for m in ftdi_sio ch341 cp210x cdc_acm pl2303 usbtmc uvcvideo btusb usbhid; do want "module $m present"; done
want 'hidraw [1-9]'
want 'blacklist 1'
want 'ttyUSB0 tags .*uaccess'
want 'ttyUSB0 acl user:bench'
want 'ttyUSB0 open ok'
if grep -q 'verify .*[1-9][0-9]* error' "$out/hardware-report.txt"; then say "FAIL: udevadm verify"; fail=1; fi
[ $fail = 0 ] || { say "hardware check failed"; exit 1; }
say "hardware check passed"
