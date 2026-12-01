#!/usr/bin/env bash
# Boots the USB image under OVMF with KVM, waits for the launcher's first frame on the serial
# console, then screendumps it, launches calcbench and gcad from the launcher, switches between
# them with the taskbar and Alt+Tab, closes gcad with its title bar button and powers off from
# the taskbar. Never opens a window: QEMU runs with -display none and is driven over QMP.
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
slow=1
[ -w /dev/kvm ] || { say "no /dev/kvm, falling back to TCG"; accel=(-accel tcg -cpu max); timeout=$((timeout * 6)); slow=6; }

case ${GPU:-llvmpipe} in
    llvmpipe) gpu_device=(-device virtio-vga); gpu_display=(-display none) ;;
    virgl) gpu_device=(-device virtio-vga-gl); gpu_display=(-display egl-headless -vnc "127.0.0.1:${VNC_DISPLAY:-77}") ;;
    *) echo "GPU must be llvmpipe or virgl" >&2; exit 2 ;;
esac

disk=$out/stick.img
rm -f "$disk"
truncate -s 16G "$disk"
dd if="$image" of="$disk" bs=4M conv=notrunc,sparse status=none
say "wrote $image to a 16 GB sparse stick"
entry=${ENTRY:-default}
case $entry in
    default) menu_downs=0 ;;
    safe) menu_downs=1 ;;
    *) echo "ENTRY must be default or safe" >&2; exit 2 ;;
esac
esp_offset=$(($(sfdisk -d "$disk" | awk -v d="${disk}1" '$1 == d { gsub(",", "", $4); print $4 }') * 512))
printf 'timeout menu-force\nconsole-mode keep\n' >"$out/loader.conf"
mcopy -o -i "$disk@@$esp_offset" "$out/loader.conf" ::/loader/loader.conf
say "boot menu forced on, entry $entry"

boot_vm() {
    : >"$serial"
    qemu-system-x86_64 \
        "${accel[@]}" -m 4096 -smp 4 -machine q35 \
        -drive if=pflash,format=raw,readonly=on,file="$code" \
        -drive if=pflash,format=raw,file="$out/vars.fd" \
        -drive if=virtio,format=raw,file="$disk" \
        "${gpu_device[@]}" -device qemu-xhci -device usb-tablet -device usb-kbd \
        -nic none "${gpu_display[@]}" \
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
    if [ "${GPU:-llvmpipe}" = virgl ]; then
        python3 "$(dirname "$0")/vnc-shot.py" 127.0.0.1 $((5900 + ${VNC_DISPLAY:-77})) "$out/$1.png"
        say "vnc frame $out/$1.png"
        return
    fi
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

key_event() {
    qmp "{\"execute\":\"input-send-event\",\"arguments\":{\"events\":[{\"type\":\"key\",\"data\":{\"down\":$2,\"key\":{\"type\":\"qcode\",\"data\":\"$1\"}}}]}}"
}

alt_tab() {
    key_event alt true
    key_event tab true
    key_event tab false
    sleep 1
    shot "$1"
    key_event alt false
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
            '/') keys slash ;;
            *) keys "$c" ;;
        esac
    done
}

at() { click $(($1 * 32767 / 1280)) $(($2 * 32767 / 800)); }
taskbar() {
    case $1 in
        suite) at 70 781 ;;
        first) at 208 781 ;;
        second) at 320 781 ;;
        power) at 1248 781 ;;
    esac
}
close_button() { at 1258 14; }

launch_tools() {
    say "launch calcbench"
    at 621 520
    sleep 12
    shot 02-calcbench
    say "back to the launcher from the taskbar"
    taskbar suite
    sleep 2
    say "launch gcad"
    at 204 330
    sleep 15
    shot 03-calcbench-and-gcad
    say "calcbench from the taskbar"
    taskbar first
    sleep 2
    shot 04-taskbar-calcbench
    say "alt tab"
    alt_tab 05-alt-tab
    sleep 2
    say "close gcad with its title bar button"
    taskbar suite
    sleep 1
    taskbar second
    sleep 2
    close_button
    sleep 3
    shot 06-gcad-closed
    if ! python3 - "$out/06-gcad-closed.png" <<'EOF'
import sys
from PIL import Image
im = Image.open(sys.argv[1]).convert("RGB")
slot = {im.getpixel((x, y)) for x in range(275, 345) for y in range(770, 796)}
sys.exit(0 if len(slot) == 1 else 1)
EOF
    then
        say "gcad is still on the taskbar after its close button"
        exit 1
    fi
    say "settings"
    at 1047 58
    sleep 2
    shot 07-settings-renderer
    keys esc
    sleep 1
    say "gcad on an example part"
    keys meta_l ret
    sleep 4
    type_text "gcad /usr/share/bench-suite/examples/lid.gcad"
    keys ret
    sleep 20
    shot 08-gcad-model
}

wait_report() {
    wait_for "bench-report: disk=" 60
    grep -o 'bench-report: .*' "$serial" | head -n1 | tee "$out/$1-report.txt"
}

field() { grep -o "$2=[^ ]*" "$out/$1-report.txt" | cut -d= -f2; }

modal_span() {
    python3 - "$1" <<'EOF'
import sys
from PIL import Image
im = Image.open(sys.argv[1]).convert("RGB")
ys = [y for y in range(90, 760) if im.getpixel((425, y)) == (23, 25, 29)]
print(ys[0], ys[-1]) if ys else sys.exit(1)
EOF
}

settings_toggle() {
    taskbar suite
    sleep 2
    at 1047 58
    sleep 2
    shot 10-settings-before
    local top bottom span
    span=$(modal_span "$out/10-settings-before.png") || { say "no settings dialog on screen"; exit 1; }
    read -r top bottom <<<"$span"
    say "settings dialog from y $top to $bottom"
    at ${KEEP_X:-437} ${KEEP_Y:-$((top + 47))}
    sleep 1
    shot 11-settings-after
    at ${DONE_X:-790} ${DONE_Y:-$((bottom - 20))}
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
    shot 12-terminal
}

power_off() {
    if [ "${1:-}" = taskbar ]; then
        taskbar power
        sleep 1
        shot 13-power-menu
        at 1176 760
    else
        qmp '{"execute":"system_powerdown"}'
    fi
    local waited=0
    while kill -0 $qemu 2>/dev/null; do
        [ $waited -ge 90 ] && { say "no poweroff after 90s"; return 1; }
        sleep 1
        waited=$((waited + 1))
    done
    say "powered off after ${waited}s"
}

pick_entry() {
    sleep $((6 * slow))
    shot 00-boot-menu
    local i
    for ((i = 0; i < menu_downs; i++)); do
        keys down
        sleep 0.5
    done
    keys ret
    say "picked entry $entry from the menu"
}

check_graphics() {
    wait_for "bench-suite session: graphics" 30
    local line
    line=$(grep -o 'bench-suite session: graphics .*' "$serial" | head -n1 | tr -d '\r')
    say "$line"
    echo "$line" >"$out/$1-graphics.txt"
    [[ $line == *"entry=$entry "* ]] || { say "booted the wrong entry, want $entry"; exit 1; }
    [[ $line == *"nvidia=not-loaded"* ]] || { say "the nvidia module loaded on a PC with no NVIDIA card"; exit 1; }
}

say "first boot of $image"
boot_vm
pick_entry
wait_for "bench-suite: first frame" "$timeout"
check_graphics first
frame=$(grep -o 'first frame [0-9.]*s after kernel start' "$serial" | head -n1)
say "launcher up: $frame (wall clock $(echo "$(date +%s.%N) - $start" | bc)s from qemu start)"
echo "$frame" >"$out/boot-time.txt"
gpu_line=$(grep -o 'bench-suite: gpu .*' "$serial" | head -n1 | tr -d '\r')
[ -n "$gpu_line" ] || { say "the launcher logged no gpu line"; exit 1; }
say "$gpu_line"
echo "$gpu_line" >"$out/gpu.txt"
if [ -n "${EXPECT_ADAPTER:-}" ] && ! grep -qi "$EXPECT_ADAPTER" "$out/gpu.txt"; then
    say "adapter does not match $EXPECT_ADAPTER"
    exit 1
fi
sleep 8
shot 01-launcher

[ "${SKIP_TOOLS:-0}" = 1 ] || launch_tools

wait_report first
stick=$(stat -c %s "$disk")
part=$(field first part)
fs=$(field first fs)
say "stick $stick bytes, BENCH_DATA partition $part, filesystem $fs"
image_bytes=$(stat -c %s "$image")
room=$((stick - image_bytes + 256 * 1024 * 1024 - 4 * 1024 * 1024))
[ "$part" -ge "$room" ] || { say "BENCH_DATA did not grow to fill the stick: $part, want at least $room"; exit 1; }
[ "$fs" -gt $((stick * 8 / 10)) ] || { say "the data filesystem did not grow"; exit 1; }
[ "$(field first home_bind)" = yes ] || { say "/home/bench is not a bind mount"; exit 1; }

settings_toggle
create_file
power_off taskbar

say "second boot"
boot_vm
pick_entry
wait_for "bench-suite: first frame" "$timeout"
check_graphics second
sleep 8
shot 20-second-boot
wait_report second
[ "$(field second persist_file)" = yes ] || { say "the file in ~ did not survive"; exit 1; }
[ "$(field second keep)" = '"source.keep":"0"' ] || { say "the launcher setting did not survive: $(field second keep)"; exit 1; }
[ "$(field second part)" = "$part" ] || { say "the partition changed between boots"; exit 1; }

shots=$(ls "$out"/0*.png | wc -l)
distinct=$(sha256sum "$out"/0*.png | cut -d' ' -f1 | sort -u | wc -l)
if [ "$shots" != "$distinct" ]; then
    say "two screendumps are identical: a step did not change the screen"
    exit 1
fi

say "checks passed"
qmp '{"execute":"quit"}' 2>/dev/null || true
