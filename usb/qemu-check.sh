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

qemu-system-x86_64 \
    "${accel[@]}" -m 4096 -smp 4 -machine q35 \
    -drive if=pflash,format=raw,readonly=on,file="$code" \
    -drive if=pflash,format=raw,file="$out/vars.fd" \
    -drive if=virtio,format=raw,file="$image",snapshot=on \
    -device virtio-vga -device qemu-xhci -device usb-tablet -device usb-kbd \
    -nic none -display none \
    -serial file:"$serial" \
    -qmp tcp:127.0.0.1:$port,server=on,wait=off &
qemu=$!
trap 'kill $qemu 2>/dev/null || true' EXIT
start=$(date +%s.%N)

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

say "booting $image"
wait_for "bench-suite: first frame" "$timeout"
frame=$(grep -o 'first frame [0-9.]*s after kernel start' "$serial" | head -n1)
say "launcher up: $frame (wall clock $(echo "$(date +%s.%N) - $start" | bc)s from qemu start)"
echo "$frame" >"$out/boot-time.txt"
sleep 8
shot 01-launcher

[ "${SKIP_TOOLS:-0}" = 1 ] || launch_tools

shots=$(ls "$out"/*.png | wc -l)
distinct=$(sha256sum "$out"/*.png | cut -d' ' -f1 | sort -u | wc -l)
if [ "$shots" != "$distinct" ]; then
    say "two screendumps are identical: a launch did not change the screen"
    exit 1
fi

say "checks passed"
qmp '{"execute":"quit"}' 2>/dev/null || true
