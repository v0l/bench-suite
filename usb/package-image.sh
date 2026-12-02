#!/usr/bin/env bash
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
image=$(realpath "$1")
tag=$2
out=$3
mkdir -p "$out"
out=$(realpath "$out")
name=bench-suite-usb-$tag
repo=${GITHUB_REPOSITORY:-v0l/bench-suite}

zstd -19 --long=27 -T0 -q -f "$image" -o "$out/$name.img.zst"
"$here/check-size.sh" "$out/$name.img.zst"

want=$(sha256sum <"$image" | cut -d' ' -f1)
got=$(zstd -dc --long=27 "$out/$name.img.zst" | sha256sum | cut -d' ' -f1)
[ "$want" = "$got" ] || { echo "$name.img.zst does not unpack to the image: $got, want $want" >&2; exit 1; }
echo "unpacks to the raw image, sha256 $want"

(cd "$out" && sha256sum "$name.img.zst" >"$name.img.zst.sha256")
sum=$(cut -d' ' -f1 "$out/$name.img.zst.sha256")
gib=$(awk -v b="$(stat -c %s "$out/$name.img.zst")" 'BEGIN { printf "%.2f", b / 1073741824 }')
line="USB stick image: $name.img.zst, $gib GiB, sha256 $sum. Unpack it and write it to a stick with dd or Rufus in DD mode. Notes: https://github.com/$repo/blob/$tag/docs/design/usb-image.md"
if [ -n "${KEY_FINGERPRINT:-}" ]; then
    line="$line. Secure Boot key SHA256 fingerprint $KEY_FINGERPRINT"
fi
printf '%s.\n' "$line" >"$out/$name.notes.txt"
cat "$out/$name.notes.txt"
