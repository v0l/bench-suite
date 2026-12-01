#!/usr/bin/env bash
# Boots the USB image under OVMF with QEMU, opens the launcher's System tab and screendumps it,
# top and bottom, for the default and the safe graphics entry. Never opens a window.
#
#   usb/system-check.sh IMAGE OUTDIR
set -euo pipefail
image=$(realpath "$1")
out=$(realpath -m "$2")
here=$(cd "$(dirname "$0")" && pwd)
port=${QMP_PORT:-4477}
mkdir -p "$out"
say() { printf '[%(%H:%M:%S)T] %s\n' -1 "$*"; }
drive() { QMP_PORT=$port SERIAL=$serial "$here/disks-qmp.sh" "$@"; }

accel=(-accel kvm -cpu host)
[ -w /dev/kvm ] || accel=(-accel tcg -cpu max)

boot() {
    local entry=$1 downs=$2
    serial=$out/$entry-serial.log
    : >"$serial"
    cp /usr/share/OVMF/OVMF_VARS_4M.fd "$out/vars.fd"
    rm -f "$out/stick.img"
    truncate -s 16G "$out/stick.img"
    dd if="$image" of="$out/stick.img" bs=4M conv=notrunc,sparse status=none
    local esp
    esp=$(($(PATH=/usr/sbin:/sbin:$PATH sfdisk -d "$out/stick.img" | awk -v d="$out/stick.img1" '$1 == d { gsub(",", "", $4); print $4 }') * 512))
    printf 'timeout menu-force\nconsole-mode keep\n' >"$out/loader.conf"
    mcopy -o -i "$out/stick.img@@$esp" "$out/loader.conf" ::/loader/loader.conf
    qemu-system-x86_64 "${accel[@]}" -m 4096 -smp 4 -machine q35 \
        -drive if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd \
        -drive if=pflash,format=raw,file="$out/vars.fd" \
        -drive if=virtio,format=raw,file="$out/stick.img" \
        -device virtio-vga -device qemu-xhci -device usb-tablet -device usb-kbd \
        -nic user,model=virtio-net-pci -display none -serial file:"$serial" \
        -qmp tcp:127.0.0.1:$port,server=on,wait=off &
    qemu=$!
    sleep 6
    for ((i = 0; i < downs; i++)); do drive key down; sleep 0.5; done
    drive key ret
    drive wait "bench-suite: first frame" 240
    sleep 8
    say "$entry: $(grep -o 'bench-suite: gpu .*' "$serial" | head -n1 | tr -d '\r')"
    drive click 488 30
    sleep 10
    drive shot "$out/$entry-system-top.png"
    drive wheel 640 500 down 20
    sleep 3
    drive shot "$out/$entry-system-bottom.png"
    say "$entry: screendumps in $out"
    drive quit || true
    wait $qemu || true
}
trap 'kill $qemu 2>/dev/null || true' EXIT

boot default 0
boot safe 1
rm -f "$out/stick.img" "$out/vars.fd"
