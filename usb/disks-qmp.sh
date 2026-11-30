#!/usr/bin/env bash
# Drives a VM from usb/disks-vm.sh over QMP: screendumps, clicks in 1280x800 coordinates, keys and typing.
#   usb/disks-qmp.sh shot FILE | click X Y | key K... | type TEXT | wait PATTERN SECONDS | quit | powerdown
set -euo pipefail
port=${QMP_PORT:-4466}
serial=${SERIAL:-}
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
move() { qmp "{\"execute\":\"input-send-event\",\"arguments\":{\"events\":[{\"type\":\"abs\",\"data\":{\"axis\":\"x\",\"value\":$(($1 * 32767 / 1280))}},{\"type\":\"abs\",\"data\":{\"axis\":\"y\",\"value\":$(($2 * 32767 / 800))}}]}}"; }
button() {
    qmp "{\"execute\":\"input-send-event\",\"arguments\":{\"events\":[{\"type\":\"btn\",\"data\":{\"down\":true,\"button\":\"left\"}}]}}" \
        "{\"execute\":\"input-send-event\",\"arguments\":{\"events\":[{\"type\":\"btn\",\"data\":{\"down\":false,\"button\":\"left\"}}]}}"
}
keys() {
    local list="" k
    for k in "$@"; do list+="{\"type\":\"qcode\",\"data\":\"$k\"},"; done
    qmp "{\"execute\":\"send-key\",\"arguments\":{\"keys\":[${list%,}]}}"
}
case $1 in
    shot)
        f=$(realpath -m "$2")
        qmp "{\"execute\":\"screendump\",\"arguments\":{\"filename\":\"$f.tmp\",\"format\":\"png\"}}"
        mv "$f.tmp" "$f"
        ;;
    click) move "$2" "$3"; button ;;
    wheel)
        move "$2" "$3"
        for ((i = 0; i < ${5:-5}; i++)); do
            qmp "{\"execute\":\"input-send-event\",\"arguments\":{\"events\":[{\"type\":\"btn\",\"data\":{\"down\":true,\"button\":\"wheel-$4\"}}]}}" \
                "{\"execute\":\"input-send-event\",\"arguments\":{\"events\":[{\"type\":\"btn\",\"data\":{\"down\":false,\"button\":\"wheel-$4\"}}]}}"
        done
        ;;
    key) shift; keys "$@" ;;
    type)
        text=$2
        for ((i = 0; i < ${#text}; i++)); do
            c=${text:i:1}
            case $c in
                ' ') keys spc ;;
                '-') keys minus ;;
                '.') keys dot ;;
                '/') keys slash ;;
                '_') keys shift minus ;;
                '|') keys shift backslash ;;
                '>') keys shift dot ;;
                '&') keys shift 7 ;;
                [A-Z]) keys shift "${c,,}" ;;
                *) keys "$c" ;;
            esac
        done
        ;;
    wait)
        waited=0
        until grep -q "$2" "$serial"; do
            [ $waited -ge "$3" ] && { echo "no '$2' after $3 s" >&2; exit 1; }
            sleep 1
            waited=$((waited + 1))
        done
        ;;
    quit) qmp '{"execute":"quit"}' ;;
    powerdown) qmp '{"execute":"system_powerdown"}' ;;
esac
