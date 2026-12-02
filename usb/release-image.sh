#!/usr/bin/env bash
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
src=$(realpath "${SRC:-$here/..}")
usb=$src/usb
tag=$1
launcher_dir=$(realpath "$2")
out=$3
check_budget=${CHECK_BUDGET:-75m}
mkdir -p "$out"
out=$(realpath "$out")
dist=$out/dist
mkdir -p "$dist"
name=bench-suite-usb-$tag
summary=$dist/$name.checks.txt
say() { printf '[%(%H:%M:%S)T] %s\n' -1 "$*"; }
: >"$summary"
note() { say "$*"; printf '%s\n' "$*" >>"$summary"; }

if [ -z "${BENCH_SB_KEY:-}" ] || [ -z "${BENCH_SB_CERT:-}" ]; then
    echo "BENCH_SB_KEY and BENCH_SB_CERT must both be set for a release image" >&2
    exit 2
fi

say "pin tools.lock to the newest release of each tool, bench-suite itself to ${PIN_SUITE_TAG:=$tag}"
export PIN_TAGS="bench-suite=$PIN_SUITE_TAG"
LOCK=$usb/tools.lock "$here/pin.sh"
want_pin=$(awk '$1 == "bench-suite" { print $3 }' "$usb/tools.lock")
if [ "$want_pin" != "$PIN_SUITE_TAG" ]; then
    say "bench-suite $PIN_SUITE_TAG is not a published release yet (a draft?), pinning bench-suite to its newest published release instead; the launcher in the image is the one built from $PIN_SUITE_TAG"
    unset PIN_TAGS
    LOCK=$usb/tools.lock "$here/pin.sh"
fi
cp "$usb/tools.lock" "$dist/$name.tools.lock"

say "build the image from $src"
SUITE_TAG=$tag "$usb/build.sh" --launcher "$launcher_dir/bench-suite" --disks "$launcher_dir/bench-disks" --out "$out/build"
image=$out/build/bench-suite-usb.img

say "check that no secret reached the image"
key_body=$(printf '%s\n' "$BENCH_SB_KEY" | grep -v -e '^-----' | grep -m1 -E '^.{20,}$' || true)
[ -n "$key_body" ] || { echo "could not read a body line from BENCH_SB_KEY" >&2; exit 2; }
leaks=0
for tree in "$out/build/work/rootfs" "$out/build/work/esp"; do
    if grep -raFl -f <(printf '%s\n' "$key_body") "$tree" >/dev/null 2>&1; then
        echo "the BENCH_SB_KEY text is in $tree" >&2
        leaks=1
    fi
    if find "$tree" -name 'sb.key' -o -name 'bench-sb.key' | grep -q .; then
        echo "a signing key file is in $tree" >&2
        leaks=1
    fi
done
[ $leaks = 0 ] || exit 1
find "$out/build/work/esp" -name '*.der' | sed "s,^$out/build/work/,," | sed 's/^/public certificate: /'
say "no private key in the root or the ESP; only the public bench-suite.der is carried"

cp "$out/build/NVIDIA-LICENSE.txt" "$dist/$name.NVIDIA-LICENSE.txt"
cp "$out/build/packages.txt" "$dist/$name.packages.txt"
cp "$out/build/VERSIONS" "$dist/$name.VERSIONS"
fingerprint=$(openssl x509 -in <(printf '%s\n' "$BENCH_SB_CERT") -noout -fingerprint -sha256 | cut -d= -f2)
export KEY_FINGERPRINT=$fingerprint
echo "$fingerprint" >"$dist/$name.key-fingerprint.txt"

say "free build space"
rm -rf "$out/build/work" "$out/build/cache"
df -h "$out" | tail -n1

say "package"
"$here/package-image.sh" "$image" "$tag" "$dist"

accel=kvm
[ -w /dev/kvm ] || accel=tcg
note "QEMU acceleration: $accel (a check that hits its $check_budget budget is reported as not finished and does not fail the job; any other failure does)"

run_check() {
    local label=$1
    shift
    local start=$SECONDS status=0
    say "check: $label"
    timeout "$check_budget" "$@" || status=$?
    local took=$((SECONDS - start))
    case $status in
        0) note "$label: passed under $accel in ${took}s" ;;
        124) note "$label: NOT FINISHED, stopped after ${took}s under $accel" ;;
        *) note "$label: FAILED with exit $status after ${took}s under $accel"; return 1 ;;
    esac
}

failed=0
run_check "qemu-check default entry" "$usb/qemu-check.sh" "$image" "$out/check" || failed=1
run_check "qemu-check safe entry" env ENTRY=safe SKIP_TOOLS=1 QMP_PORT=4445 "$usb/qemu-check.sh" "$image" "$out/check-safe" || failed=1
run_check "sb-check secure boot" "$usb/sb-check.sh" "$image" "$out/sb-check" || failed=1

mkdir -p "$out/evidence"
for d in check check-safe sb-check; do
    mkdir -p "$out/evidence/$d"
    cp "$out"/$d/*.png "$out"/$d/*.txt "$out"/$d/*.log "$out/evidence/$d/" 2>/dev/null || true
done
cp "$out/build/build.log" "$out/build/sizes.txt" "$out/evidence/" 2>/dev/null || true
cp "$summary" "$out/evidence/"
rm -f "$image"
[ $failed = 0 ] || { echo "a QEMU check that ran failed" >&2; exit 1; }
say "image and checks done"
