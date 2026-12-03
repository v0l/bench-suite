#!/usr/bin/env bash
# Secure Boot check of the USB image under OVMF with the Microsoft keys enrolled.
#
#   usb/sb-check.sh SIGNED_IMAGE OUTDIR [UNSIGNED_IMAGE]
#
# SIGNED_IMAGE is built with BENCH_SB_KEY and BENCH_SB_CERT. Without UNSIGNED_IMAGE the unsigned case
# uses a copy of the signed image with every signature stripped by sbattach.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
signed=$(realpath "$1")
out=${2:-$(dirname "$signed")/sb-check}
unsigned=${3:+$(realpath "$3")}
mkdir -p "$out"
out=$(realpath "$out")
rm -f "$out"/*.png "$out"/*.log "$out"/*.txt "$out"/{stick,tampered,unsigned,unsigned-src}.img
port=${QMP_PORT:-4450}
timeout=${BOOT_TIMEOUT:-180}
ovmf=/usr/share/OVMF
serial=$out/serial.log
qemu=""
say() { printf '[%(%H:%M:%S)T] %s\n' -1 "$*" | tee -a "$out/sb-check.txt"; }
fail() { say "FAIL: $*"; exit 1; }
sbin() { PATH=/usr/sbin:/sbin:$PATH "$@"; }

accel=(-accel kvm -cpu host)
[ -w /dev/kvm ] || { say "no /dev/kvm, falling back to TCG"; accel=(-accel tcg -cpu max); timeout=$((timeout * 6)); }

esp_offset() { echo $(($(sbin sfdisk -d "$1" | awk -v d="${1}1" '$1 == d { gsub(",", "", $4); print $4 }') * 512)); }
esp() { local disk=$1; shift; "$@" -i "$disk@@$(esp_offset "$disk")"; }
uki_name() { esp "$1" mdir -b ::/EFI/Linux | grep -o 'bench-suite-[^/]*\.efi' | head -n1; }

stick() {
    local image=$1 disk=$2
    rm -f "$disk"
    truncate -s 16G "$disk"
    dd if="$image" of="$disk" bs=4M conv=notrunc,sparse status=none
    printf 'timeout menu-force\nconsole-mode keep\n' >"$out/loader.conf"
    esp "$disk" mcopy -o "$out/loader.conf" ::/loader/loader.conf
}

boot() {
    local disk=$1 vars=$2 mode=$3 name=$4 size=${5:-1280x800}
    local code=$ovmf/OVMF_CODE_4M.secboot.fd machine=(-machine q35,smm=on -global driver=cfi.pflash01,property=secure,value=on)
    if [ "$mode" = off ]; then
        code=$ovmf/OVMF_CODE_4M.fd
        machine=(-machine q35)
    fi
    serial=$out/$name.log
    : >"$serial"
    qemu-system-x86_64 "${accel[@]}" -m 4096 -smp 4 "${machine[@]}" \
        -drive if=pflash,format=raw,readonly=on,file="$code" \
        -drive if=pflash,format=raw,file="$vars" \
        -drive if=virtio,format=raw,file="$disk" \
        -device "virtio-vga,xres=${size%x*},yres=${size#*x}" -device qemu-xhci -device usb-tablet -device usb-kbd \
        -smbios type=11,value=io.systemd.credential:bench.check-modules=1 \
        -nic none -display none -serial file:"$serial" \
        -qmp tcp:127.0.0.1:$port,server=on,wait=off &
    qemu=$!
    width=${size%x*}
    height=${size#*x}
    say "boot $name: secure boot $mode, $size"
}
trap 'kill $qemu 2>/dev/null || true' EXIT

qmp() {
    exec 3<>/dev/tcp/127.0.0.1/$port
    read -r -t 5 _ <&3
    printf '{"execute":"qmp_capabilities"}\n' >&3
    read -r -t 5 _ <&3
    local cmd line
    for cmd in "$@"; do
        printf '%s\n' "$cmd" >&3
        while read -r -t 10 line <&3; do
            case $line in *'"return"'*|*'"error"'*) [[ $line == *'"error"'* ]] && echo "qmp: $line" >&2; break ;; esac
        done
    done
    exec 3<&-
}
key() { qmp "{\"execute\":\"send-key\",\"arguments\":{\"keys\":[{\"type\":\"qcode\",\"data\":\"$1\"}]}}"; sleep 0.4; }
press() { local k=$1 n=${2:-1} i; for ((i = 0; i < n; i++)); do key "$k"; done; }
click() {
    qmp "{\"execute\":\"input-send-event\",\"arguments\":{\"events\":[{\"type\":\"abs\",\"data\":{\"axis\":\"x\",\"value\":$(($1 * 32767 / width))}},{\"type\":\"abs\",\"data\":{\"axis\":\"y\",\"value\":$(($2 * 32767 / height))}}]}}"
    sleep 0.3
    qmp "{\"execute\":\"input-send-event\",\"arguments\":{\"events\":[{\"type\":\"btn\",\"data\":{\"down\":true,\"button\":\"left\"}}]}}" \
        "{\"execute\":\"input-send-event\",\"arguments\":{\"events\":[{\"type\":\"btn\",\"data\":{\"down\":false,\"button\":\"left\"}}]}}"
}
shot() {
    qmp "{\"execute\":\"screendump\",\"arguments\":{\"filename\":\"$out/$1.tmp\",\"format\":\"png\"}}"
    mv "$out/$1.tmp" "$out/$1.png"
    say "screendump $out/$1.png"
}
wait_for() {
    local pattern=$1 limit=${2:-$timeout} waited=0
    until grep -aq "$pattern" "$serial"; do
        kill -0 "$qemu" 2>/dev/null || fail "qemu exited waiting for '$pattern'"
        [ $waited -ge "$limit" ] && fail "no '$pattern' after ${limit}s in $serial"
        sleep 1
        waited=$((waited + 1))
    done
}
gone_for() {
    local pattern=$1 limit=$2 waited=0
    while [ $waited -lt "$limit" ]; do
        grep -aq "$pattern" "$serial" && fail "'$pattern' showed in $serial"
        sleep 1
        waited=$((waited + 1))
    done
}
quit() {
    qmp '{"execute":"quit"}' 2>/dev/null || true
    wait "$qemu" 2>/dev/null || true
}
line() { grep -ao "$1.*" "$serial" | head -n1 | tr -d '\r'; }
pick_entry() {
    wait_for "Bench Suite (Safe graphics)" 60
    sleep 1
    shot "$1"
    press down "$2"
    key ret
}
pick_row() {
    local name=$1 pattern=$2 rows
    shot "$name"
    rows=$(python3 "$here/mok-row.py" "$out/$name.png" "$pattern" 2>"$out/$name.rows") || fail "no row matching '$pattern' in the picker: $(tr '\n' '|' <"$out/$name.rows")"
    say "picker row '$pattern' is $rows down"
    press down "$rows"
    key ret
    sleep 1
}
report() {
    wait_for "bench-report: secureboot=" 60
    local got
    got=$(line "bench-report: secureboot=")
    say "$got"
    [[ $got == *"$1"* ]] || fail "want '$1'"
}

say "1. signed image, Microsoft keys, first boot: shim refuses systemd-boot and starts MokManager"
cp "$ovmf/OVMF_VARS_4M.ms.fd" "$out/vars-ms.fd"
stick "$signed" "$out/stick.img"
boot "$out/stick.img" "$out/vars-ms.fd" on 1-first-boot
wait_for "Verification failed: (0x1A) Security Violation" 60
shot 01-shim-refuses-before-enrol
key ret
wait_for "Press any key to perform MOK management" 30
shot 02-mok-countdown
key spc
wait_for "Enroll key from disk" 20
sleep 1
shot 03-mok-menu
press down 1
key ret
wait_for "Select Key" 20
sleep 1
key ret
sleep 1
key ret
sleep 1
pick_row 04a-mok-folder-pick 'BOOT'
pick_row 04-mok-file-pick 'bench-suite\.der'
wait_for "View key 0" 20
sleep 1
key ret
sleep 1
shot 05-mok-view-key
key ret
sleep 1
press down 1
key ret
wait_for "Enroll the key(s)?" 20
sleep 1
shot 06-mok-confirm
press down 1
key ret
wait_for "Reboot" 20
sleep 1
shot 07-mok-reboot
: >"$serial"
key ret
say "enrolled; rebooting into the stick"
pick_entry 08-boot-menu 0
wait_for "bench-suite: first frame" "$timeout"
first=$(line "bench-suite: first frame")
say "$first"
grep -aq "bench-suite session: graphics entry=default" "$serial" || fail "did not boot the default entry"
report "secureboot=on key=enrolled lockdown=integrity"
grep -a "bench-suite: Secure Boot:" "$serial" | grep -q "on, key enrolled" || fail "the launcher did not log Secure Boot: on, key enrolled"
grep -ao "bench-report: module .*" "$serial" | tr -d '\r' | tee "$out/modules.txt"
grep -ao "bench-report: kernel .*" "$serial" | tr -d '\r' >>"$out/modules.txt" || true
grep -q "module nvidia signer=Bench" "$out/modules.txt" || fail "nvidia.ko is not signed with the image key"
if grep -E "^bench-report: module " "$out/modules.txt" | grep -qv "load=No_such_device"; then
    fail "an NVIDIA module was refused for a reason other than no card: $(grep -v No_such_device "$out/modules.txt" | head -n2)"
fi
if grep -qi "rejected\|verification failed\|Loading of unsigned" "$out/modules.txt"; then
    fail "the kernel rejected an NVIDIA module signature"
fi
say "NVIDIA modules: signature accepted under lockdown, init stops with No such device (no NVIDIA card in QEMU)"
sleep 8
shot 10-launcher-secure-boot
click 1047 58
sleep 2
shot 11-settings-key-enrolled
quit

say "2. the same stick, Safe graphics entry, still Secure Boot"
boot "$out/stick.img" "$out/vars-ms.fd" on 2-safe
pick_entry 20-boot-menu-safe 1
wait_for "bench-suite: first frame" "$timeout"
grep -aq "bench-suite session: graphics entry=safe nvidia=not-loaded" "$serial" || fail "safe entry graphics line: $(line 'bench-suite session: graphics')"
report "secureboot=on key=enrolled"
sleep 8
shot 21-safe-launcher
quit

say "3. phone width settings line"
boot "$out/stick.img" "$out/vars-ms.fd" on 3-phone 390x844
pick_entry 30-boot-menu-phone 0
wait_for "bench-suite: first frame" "$timeout"
sleep 8
shot 31-phone-launcher
click "${PHONE_SETTINGS_X:-149}" "${PHONE_SETTINGS_Y:-137}"
sleep 2
shot 32-phone-settings
quit

say "4. tampered UKI: one byte flipped"
cp "$out/stick.img" "$out/tampered.img"
uki=$(uki_name "$out/tampered.img")
esp "$out/tampered.img" mcopy -o "::/EFI/Linux/$uki" "$out/uki.efi"
size=$(stat -c %s "$out/uki.efi")
at=$((size / 2))
old=$(od -An -tu1 -j "$at" -N1 "$out/uki.efi" | tr -d ' ')
printf "$(printf '\\%03o' $(((old ^ 0x01) & 0xff)))" | dd of="$out/uki.efi" bs=1 seek="$at" conv=notrunc status=none
say "flipped byte $at of $uki ($old to $((old ^ 1)))"
esp "$out/tampered.img" mcopy -o "$out/uki.efi" "::/EFI/Linux/$uki"
rm -f "$out/uki.efi"
boot "$out/tampered.img" "$out/vars-ms.fd" on 4-tampered
pick_entry 40-boot-menu-tampered 0
wait_for "Error loading .EFI.Linux" 30
shot 41-tampered-refused
grep -aoE "Verification failed: [A-Za-z ]*|Error loading [^:]*: Security violation" "$serial" | tr -d '\r' | sort -u | tee "$out/tampered.txt"
grep -q "Verification failed: Security Policy Violation" "$out/tampered.txt" || fail "no verification failure for the tampered UKI"
gone_for "Linux version" 15
quit
rm -f "$out/tampered.img"

say "5. unsigned image, Secure Boot on: refused"
if [ -z "$unsigned" ]; then
    unsigned=$out/unsigned-src.img
    cp --sparse=always "$signed" "$unsigned"
    uki=$(uki_name "$unsigned")
    for f in EFI/BOOT/grubx64.efi "EFI/Linux/$uki"; do
        esp "$unsigned" mcopy -o "::/$f" "$out/strip.efi"
        sbattach --remove "$out/strip.efi"
        esp "$unsigned" mcopy -o "$out/strip.efi" "::/$f"
    done
    esp "$unsigned" mdel ::/EFI/BOOT/bench-suite.der
    rm -f "$out/strip.efi"
    say "made an unsigned copy with sbattach --remove"
fi
stick "$unsigned" "$out/unsigned.img"
cp "$ovmf/OVMF_VARS_4M.ms.fd" "$out/vars-unsigned.fd"
boot "$out/unsigned.img" "$out/vars-unsigned.fd" on 5-unsigned
wait_for "Verification failed: (0x1A) Security Violation" 60
shot 50-unsigned-refused
grep -a "Verification failed" "$serial" | head -n1 | sed 's/\x1b\[[0-9;=?]*[a-zA-Z]//g; s/[│┌┐└┘─]//g' | tr -s ' ' | tee "$out/unsigned.txt"
key ret
wait_for "Press any key to perform MOK management" 30
gone_for "Linux version" 15
shot 51-unsigned-no-boot
quit

say "6. unsigned image, Secure Boot off: boots as before"
cp "$ovmf/OVMF_VARS_4M.fd" "$out/vars-off.fd"
boot "$out/unsigned.img" "$out/vars-off.fd" off 6-unsigned-sb-off
pick_entry 60-boot-menu-sb-off 0
wait_for "bench-suite: first frame" "$timeout"
report "secureboot=off"
sleep 8
shot 61-unsigned-sb-off-launcher
quit
rm -f "$out/unsigned.img" "$out/unsigned-src.img"

say "7. signed image on a PC with Secure Boot off and no key enrolled: the enrol steps show"
cp "$ovmf/OVMF_VARS_4M.fd" "$out/vars-off-signed.fd"
stick "$signed" "$out/stick.img"
boot "$out/stick.img" "$out/vars-off-signed.fd" off 7-signed-sb-off
pick_entry 70-boot-menu-signed-sb-off 0
wait_for "bench-suite: first frame" "$timeout"
report "secureboot=off key=not-enrolled"
sleep 8
click 1047 58
sleep 2
shot 71-settings-key-not-enrolled
quit
rm -f "$out/stick.img"

changed() {
    [ "$(sha256sum <"$out/$1.png")" != "$(sha256sum <"$out/$2.png")" ] || fail "$2 is the same screen as $1"
}
changed 01-shim-refuses-before-enrol 03-mok-menu
changed 06-mok-confirm 07-mok-reboot
changed 10-launcher-secure-boot 11-settings-key-enrolled
changed 31-phone-launcher 32-phone-settings
changed 40-boot-menu-tampered 41-tampered-refused
changed 50-unsigned-refused 51-unsigned-no-boot
say "secure boot checks passed"
