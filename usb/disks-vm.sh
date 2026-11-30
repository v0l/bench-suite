#!/usr/bin/env bash
# Builds the test disks and the stick for the Disks checks, then boots one VM.
#   usb/disks-vm.sh IMAGE OUTDIR setup        make stick.img and the disk images
#   usb/disks-vm.sh IMAGE OUTDIR boot A|B|C   boot with a disk set: A ext4,exfat,ntfs  B the same reversed  C another machine
set -euo pipefail
image=$(realpath "$1")
out=$(realpath "$2")
here=$(cd "$(dirname "$0")" && pwd)
port=${QMP_PORT:-4466}
sbin() { PATH=/usr/sbin:/sbin:$PATH "$@"; }
say() { printf '[%(%H:%M:%S)T] %s\n' -1 "$*"; }

data_partition() {
    sbin sfdisk -d "$1" | awk -v d="${1}3" '$1 == d { gsub(",", "", $4); gsub(",", "", $6); print $4, $6 }'
}

put_guest_script() {
    local stick=$1 start size
    read -r start size < <(data_partition "$stick")
    dd if="$stick" of="$out/data.img" bs=512 skip="$start" count="$size" status=none
    sbin debugfs -w -R "write $here/disks-guest.sh home/disks-guest.sh" "$out/data.img" >/dev/null
    dd if="$out/data.img" of="$stick" bs=512 seek="$start" conv=notrunc status=none
    rm -f "$out/data.img"
}

setup() {
    mkdir -p "$out/files"
    echo "hello-from-ext4" >"$out/files/hello.txt"
    rm -f "$out"/disk-*.img
    truncate -s 256M "$out/disk-ext4.img"
    sbin mkfs.ext4 -q -F -L PHOTOS -U 1a2b3c4d-5e6f-4a8b-9c0d-112233445566 -d "$out/files" "$out/disk-ext4.img"
    truncate -s 256M "$out/disk-exfat.img"
    sbin mkfs.exfat -q -L CARD "$out/disk-exfat.img"
    truncate -s 256M "$out/disk-ntfs.img"
    sbin mkntfs -Q -F -q -L WINDOWS "$out/disk-ntfs.img" 2>/dev/null || true
    if [ -s "$out/disk-ntfs.img" ] && echo "hello-from-ntfs" >"$out/files/ntfs.txt" &&
        sbin ntfscp -f "$out/disk-ntfs.img" "$out/files/ntfs.txt" hello.txt; then
        say "ntfs disk made"
    else
        say "skipped ntfs: no ntfs-3g tools on this host"
        rm -f "$out/disk-ntfs.img"
    fi
    truncate -s 256M "$out/disk-other.img"
    sbin mkfs.ext4 -q -F -L SPARE -U 9f8e7d6c-0000-4000-8000-aabbccddeeff "$out/disk-other.img"
    truncate -s 64M "$out/disk-dirty.img"
    sbin mkfs.ext4 -q -F -L DIRTY -U d1d1d1d1-0000-4000-8000-000000000001 -d "$out/files" "$out/disk-dirty.img"

    rm -f "$out/stick.img"
    truncate -s 16G "$out/stick.img"
    dd if="$image" of="$out/stick.img" bs=4M conv=notrunc,sparse status=none
    put_guest_script "$out/stick.img"
    cp /usr/share/OVMF/OVMF_VARS_4M.fd "$out/vars.fd"
    say "stick and disks ready in $out"
}

boot() {
    local set=$1 stick=${STICK:-$out/stick.img} vars=${VARS:-$out/vars.fd} disks=()
    case $set in
        A) disks=(disk-ext4 disk-exfat disk-ntfs) ;;
        B) disks=(disk-ntfs disk-exfat disk-ext4) ;;
        C) disks=(disk-other disk-ext4) ;;
        D) disks=(disk-ext4 disk-exfat disk-ntfs disk-dirty) ;;
        *) echo "set must be A, B, C or D" >&2; exit 2 ;;
    esac
    local drives=() d
    for d in "${disks[@]}"; do
        [ -f "$out/$d.img" ] && drives+=(-drive "if=virtio,format=raw,file=$out/$d.img")
    done
    : >"$out/serial.log"
    exec qemu-system-x86_64 -accel kvm -cpu host -m 4096 -smp 4 -machine q35 \
        -drive if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd \
        -drive if=pflash,format=raw,file="$vars" \
        -drive if=virtio,format=raw,file="$stick" \
        "${drives[@]}" \
        -device virtio-vga -device qemu-xhci -device usb-tablet -device usb-kbd \
        -nic none -display none -serial file:"$out/serial.log" \
        -qmp tcp:127.0.0.1:$port,server=on,wait=off
}

case ${3:-} in
    setup) setup ;;
    boot) boot "${4:-A}" ;;
    *) echo "usage: $0 IMAGE OUTDIR setup|boot SET" >&2; exit 2 ;;
esac
