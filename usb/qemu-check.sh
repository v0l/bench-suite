#!/usr/bin/env bash
# Boots the USB image under OVMF with KVM, waits for the launcher's first frame on the serial
# console, then screendumps it, launches calcbench and gcad from the launcher and screendumps
# each tab. Never opens a window: QEMU runs with -display none and is driven over QMP.
#
#   usb/qemu-check.sh IMAGE OUTDIR
set -euo pipefail

image=$(realpath "$1")
out=${2:-$(dirname "$image")/check}
mkdir -p "$out"
out=$(realpath "$out")
rm -f "$out"/*.png
port=${QMP_PORT:-4444}
timeout=${BOOT_TIMEOUT:-180}
code=/usr/share/OVMF/OVMF_CODE_4M.fd
cp /usr/share/OVMF/OVMF_VARS_4M.fd "$out/vars.fd"
serial=$out/serial.log
: >"$serial"

say() { printf '[%(%H:%M:%S)T] %s\n' -1 "$*"; }

accel=(-accel kvm -cpu host)
[ -w /dev/kvm ] || { say "no /dev/kvm, falling back to TCG"; accel=(-accel tcg -cpu max); timeout=$((timeout * 6)); }

disk=$out/stick.img
rm -f "$disk"
truncate -s 16G "$disk"
dd if="$image" of="$disk" bs=4M conv=notrunc,sparse status=none
say "wrote $image to a 16 GB sparse stick"

boot_vm() {
    : >"$serial"
    qemu-system-x86_64 \
        "${accel[@]}" -m 4096 -smp 4 -machine q35 \
        -drive if=pflash,format=raw,readonly=on,file="$code" \
        -drive if=pflash,format=raw,file="$out/vars.fd" \
        -drive if=virtio,format=raw,file="$disk" \
        -device virtio-vga -device qemu-xhci -device usb-tablet -device usb-kbd \
        -nic none -display none \
        -serial file:"$serial" \
        -qmp tcp:127.0.0.1:$port,server=on,wait=off &
    qemu=$!
    start=$(date +%s.%N)
}
trap 'kill $qemu 2>/dev/null || true' EXIT

qmp() {
    exec 3<>/dev/tcp/127.0.0.1/$port
    read -r -t 5 _ <&3
    printf '{"execute":"qmp_capabilities"}\n' >&3
    read -r -t 5 _ <&3
    local cmd
    for cmd in "$@"; do
        printf '%s\n' "$cmd" >&3
        local line
        while read -r -t 10 line <&3; do
            case $line in *'"return"'*|*'"error"'*) [[ $line == *'"error"'* ]] && echo "qmp: $line" >&2; break ;; esac
        done
    done
    exec 3<&-
}

wait_for() {
    local pattern=$1 limit=$2 waited=0
    until grep -q "$pattern" "$serial"; do
        kill -0 $qemu 2>/dev/null || { say "qemu exited"; return 1; }
        [ $waited -ge $limit ] && { say "no '$pattern' after ${limit}s"; return 1; }
        sleep 1
        waited=$((waited + 1))
    done
}

shot() {
    qmp "{\"execute\":\"screendump\",\"arguments\":{\"filename\":\"$out/$1.ppm\",\"format\":\"png\"}}"
    mv "$out/$1.ppm" "$out/$1.png"
    say "screendump $out/$1.png"
}

click() {
    local x=$1 y=$2
    qmp "{\"execute\":\"input-send-event\",\"arguments\":{\"events\":[{\"type\":\"abs\",\"data\":{\"axis\":\"x\",\"value\":$x}},{\"type\":\"abs\",\"data\":{\"axis\":\"y\",\"value\":$y}}]}}"
    sleep 0.3
    qmp "{\"execute\":\"input-send-event\",\"arguments\":{\"events\":[{\"type\":\"btn\",\"data\":{\"down\":true,\"button\":\"left\"}}]}}" \
        "{\"execute\":\"input-send-event\",\"arguments\":{\"events\":[{\"type\":\"btn\",\"data\":{\"down\":false,\"button\":\"left\"}}]}}"
}

keys() {
    local list="" k
    for k in "$@"; do list+="{\"type\":\"qcode\",\"data\":\"$k\"},"; done
    qmp "{\"execute\":\"send-key\",\"arguments\":{\"keys\":[${list%,}]}}"
}

type_text() {
    local text=$1 i c
    for ((i = 0; i < ${#text}; i++)); do
        c=${text:i:1}
        case $c in
            ' ') keys spc ;;
            '-') keys minus ;;
            '.') keys dot ;;
            *) keys "$c" ;;
        esac
    done
}

launch_tools() {
    local w=1280 h=800
    at() { click $(($1 * 32767 / w)) $(($2 * 32767 / h)); }
    say "launch calcbench"
    at 621 516
    sleep 12
    shot 02-calcbench
    keys meta_l 1
    sleep 2
    say "launch gcad"
    at 204 326
    sleep 15
    shot 03-gcad
    keys meta_l 1
    sleep 3
    shot 04-launcher-with-tabs
}

wait_report() {
    wait_for "bench-report: disk=" 60
    grep -o 'bench-report: .*' "$serial" | head -n1 | tee "$out/$1-report.txt"
}

field() { grep -o "$2=[^ ]*" "$out/$1-report.txt" | cut -d= -f2; }

settings_toggle() {
    local w=1280 h=800
    at() { click $(($1 * 32767 / w)) $(($2 * 32767 / h)); }
    at 1047 54
    sleep 2
    shot 05-settings-before
    at ${KEEP_X:-437} ${KEEP_Y:-343}
    sleep 1
    shot 06-settings-after
    at ${DONE_X:-790} ${DONE_Y:-510}
    sleep 40
}

create_file() {
    keys meta_l ret
    sleep 3
    type_text "touch persist-check"
    keys ret
    sleep 1
    type_text "sync"
    keys ret
    sleep 2
    shot 07-terminal
}

power_off() {
    qmp '{"execute":"system_powerdown"}'
    local waited=0
    while kill -0 $qemu 2>/dev/null; do
        [ $waited -ge 90 ] && { say "no poweroff after 90s"; return 1; }
        sleep 1
        waited=$((waited + 1))
    done
    say "powered off after ${waited}s"
}

say "first boot of $image"
boot_vm
wait_for "bench-suite: first frame" "$timeout"
frame=$(grep -o 'first frame [0-9.]*s after kernel start' "$serial" | head -n1)
say "launcher up: $frame (wall clock $(echo "$(date +%s.%N) - $start" | bc)s from qemu start)"
echo "$frame" >"$out/boot-time.txt"
sleep 8
shot 01-launcher

[ "${SKIP_TOOLS:-0}" = 1 ] || launch_tools

wait_report first
stick=$(stat -c %s "$disk")
part=$(field first part)
fs=$(field first fs)
say "stick $stick bytes, BENCH_DATA partition $part, filesystem $fs"
[ "$part" -gt $((stick * 9 / 10)) ] || { say "BENCH_DATA did not grow to fill the stick"; exit 1; }
[ "$fs" -gt $((stick * 8 / 10)) ] || { say "the data filesystem did not grow"; exit 1; }
[ "$(field first home_bind)" = yes ] || { say "/home/bench is not a bind mount"; exit 1; }

settings_toggle
create_file
power_off

say "second boot"
boot_vm
wait_for "bench-suite: first frame" "$timeout"
sleep 8
shot 08-second-boot
wait_report second
[ "$(field second persist_file)" = yes ] || { say "the file in ~ did not survive"; exit 1; }
[ "$(field second keep)" = '"source.keep":"0"' ] || { say "the launcher setting did not survive: $(field second keep)"; exit 1; }
[ "$(field second part)" = "$part" ] || { say "the partition changed between boots"; exit 1; }

shots=$(ls "$out"/*.png | wc -l)
distinct=$(sha256sum "$out"/*.png | cut -d' ' -f1 | sort -u | wc -l)
if [ "$shots" != "$distinct" ]; then
    say "two screendumps are identical: a step did not change the screen"
    exit 1
fi

say "checks passed"
qmp '{"execute":"quit"}' 2>/dev/null || true
