#!/usr/bin/env bash
# Builds the bench suite USB image: a GPT disk with an ESP (systemd-boot and a UKI) and a
# read-only zstd squashfs root holding Debian 13, labwc, waybar, greetd and every tool in tools.lock.
# Runs as root in a debian:trixie container (see .github/workflows/ci.yml).
#
#   usb/build.sh [--launcher PATH] [--disks PATH] [--out DIR]
#
# --launcher puts a locally built bench-suite in the image instead of the pinned release.
# --disks is the bench-disks helper; by default the one beside --launcher.
# BENCH_SB_KEY and BENCH_SB_CERT (a path, or the PEM text itself) sign the boot chain for Secure Boot.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
out=${OUT:-$here/../target/usb}
launcher=""
disks=""
while [ $# -gt 0 ]; do
    case $1 in
        --launcher) launcher=$(realpath "$2"); shift 2 ;;
        --disks) disks=$(realpath "$2"); shift 2 ;;
        --out) out=$2; shift 2 ;;
        *) echo "unknown argument $1" >&2; exit 2 ;;
    esac
done
if [ -z "$disks" ] && [ -n "$launcher" ] && [ -x "$(dirname "$launcher")/bench-disks" ]; then
    disks=$(dirname "$launcher")/bench-disks
fi
[ -x "$disks" ] || { echo "no bench-disks helper: pass --disks PATH" >&2; exit 2; }
mkdir -p "$out"
out=$(realpath "$out")
work=${WORK:-$out/work}
cache=${CACHE:-$out/cache}
log=$out/build.log
seed_dir=usr/lib/bench-suite/seed

exec > >(tee "$log") 2>&1
say() { printf '[%(%H:%M:%S)T] %s\n' -1 "$*"; }

[ "$(id -u)" = 0 ] || { echo "run as root, in a debian:trixie container" >&2; exit 1; }

suite_tag=${SUITE_TAG:-$(awk '$1 == "bench-suite" { print $3 }' "$here/tools.lock")}
rm -rf "$work"
mkdir -p "$work" "$cache"
root=$work/rootfs
esp=$work/esp

keys=$work/keys
mkdir -p "$keys"
chmod 0700 "$keys"
trap 'rm -rf "$keys"' EXIT
pem() {
    local value=$1 dest=$2
    if [[ $value == -----BEGIN* ]]; then
        (umask 077 && printf '%s\n' "$value" >"$dest")
    else
        install -m 0600 "$value" "$dest"
    fi
}
signed=0
if [ -n "${BENCH_SB_KEY:-}" ] || [ -n "${BENCH_SB_CERT:-}" ]; then
    [ -n "${BENCH_SB_KEY:-}" ] && [ -n "${BENCH_SB_CERT:-}" ] ||
        { echo "set both BENCH_SB_KEY and BENCH_SB_CERT, or neither" >&2; exit 2; }
    pem "$BENCH_SB_KEY" "$keys/sb.key"
    pem "$BENCH_SB_CERT" "$keys/sb.crt"
    openssl x509 -in "$keys/sb.crt" -outform DER -out "$keys/sb.der"
    [ "$(openssl x509 -in "$keys/sb.crt" -noout -pubkey)" = "$(openssl pkey -in "$keys/sb.key" -pubout)" ] ||
        { echo "BENCH_SB_KEY does not match BENCH_SB_CERT" >&2; exit 2; }
    signed=1
    export BENCH_SB_KEY_FILE=$keys/sb.key BENCH_SB_CERT_FILE=$keys/sb.crt
    say "secure boot: signing with $(openssl x509 -in "$keys/sb.crt" -noout -subject)"
else
    say "secure boot: no BENCH_SB_KEY, the image is unsigned and needs Secure Boot off"
fi

packages=$(grep -v '^#' "$here/packages" | grep -v '^$' | paste -sd, -)
nvidia_hook=()
rm -f "$out/NVIDIA-LICENSE.txt"
if [ "${NVIDIA:-1}" = 1 ]; then
    nvidia_hook=(--customize-hook="$here/nvidia.sh \"\$1\" $out")
fi
say "mmdebstrap trixie"
mmdebstrap --variant=minbase --mode=root --components=main,non-free-firmware \
    --include="$packages" \
    --setup-hook='mkdir -p "$1/etc/dracut.conf.d"' \
    --setup-hook="cp $here/rootfs/etc/dracut.conf.d/10-bench.conf \"\$1/etc/dracut.conf.d/\"" \
    "${nvidia_hook[@]}" \
    --customize-hook='chroot "$1" dpkg-query -W -f="\${Package} \${Version}\n" > "$1/usr/share/doc/packages.txt"' \
    trixie "$root" http://deb.debian.org/debian
cp "$root/usr/share/doc/packages.txt" "$out/packages.txt"

fetch() {
    local url=$1 sum=$2 dest=$cache/$2
    if [ ! -f "$dest" ]; then
        curl -fsSL --retry 3 -o "$dest.part" "$url"
        mv "$dest.part" "$dest"
    fi
    local got
    got=$(sha256sum "$dest" | cut -d' ' -f1)
    if [ "$got" != "$sum" ]; then
        rm -f "$dest"
        echo "$url: sha256 $got, want $sum" >&2
        exit 1
    fi
    printf '%s' "$dest"
}

seed=$root/$seed_dir
mkdir -p "$seed" "$root/usr/local/bin"
: >"$seed/VERSIONS"
grep -v '^#' "$here/tools.lock" | grep -v '^$' | while read -r name repo tag bin cli asset sum source src_sum; do
    if [ "$tag" = "-" ]; then
        say "skip $name: no release yet"
        continue
    fi
    say "seed $name $tag"
    home=$seed/$name
    mkdir -p "$home/source"
    file=$(fetch "https://github.com/$repo/releases/download/$tag/$asset" "$sum")
    case $asset in
        *.tar.gz)
            staging=$work/unpack-$name
            rm -rf "$staging"
            mkdir -p "$staging"
            tar -xzf "$file" -C "$staging"
            main=$(find "$staging" -type f -name "$bin" | head -n1)
            [ -n "$main" ] || { echo "$bin is not in $asset" >&2; exit 1; }
            cp -r --no-preserve=ownership "$(dirname "$main")/." "$home/"
            rm -rf "$staging"
            ;;
        *)
            install -m 0755 "$file" "$home/$bin"
            ;;
    esac
    if [ "$name" = bench-suite ] && [ -n "$launcher" ]; then
        say "bench-suite: using $launcher"
        install -m 0755 "$launcher" "$home/$bin"
    fi
    chmod 0755 "$home/$bin"

    if [ "$source" = archive ]; then
        src=$(fetch "https://github.com/$repo/archive/refs/tags/$tag.tar.gz" "$src_sum")
        from=archive
    else
        src=$(fetch "https://github.com/$repo/releases/download/$tag/$source" "$src_sum")
        from=release
    fi
    kept=$name-$tag.tar.gz
    cp "$src" "$home/source/$kept"
    printf '%s' "$from" >"$home/source/$kept.from"
    printf '%s  %s\n' "$src_sum" "$kept" >"$home/source/SHA256SUMS"

    printf '%s %s\n' "$name" "${tag#v}" >>"$seed/VERSIONS"
    if [ "$cli" != "-" ]; then
        [ -x "$home/$cli" ] || { echo "$name: no $cli in the release" >&2; exit 1; }
        ln -sf "/$seed_dir/$name/$cli" "$root/usr/local/bin/$cli"
    fi
done
cp "$seed/VERSIONS" "$out/VERSIONS"

say "configure"
cp -r --no-preserve=ownership "$here/rootfs/." "$root/"
chown -R root:root "$root/etc" "$root/usr/lib/bench-suite" "$root/usr/share/bench-suite"
chmod 0755 "$root/usr/lib/bench-suite/launch" "$root/usr/lib/bench-suite/session" \
    "$root/usr/lib/bench-suite/grow-data" "$root/usr/lib/bench-suite/report" \
    "$root/usr/lib/bench-suite/focus-launcher" "$root/usr/lib/bench-suite/graphics" \
    "$root/usr/lib/bench-suite/open-disks"
install -m 0755 "$disks" "$root/usr/lib/bench-suite/bench-disks"
ln -sf /usr/lib/bench-suite/bench-disks "$root/usr/local/bin/bench-disks"
install -m 0644 "$here"/udev/*.rules "$root/usr/lib/udev/rules.d/"
install -m 0755 "$here/hardware-guest.sh" "$root/usr/lib/bench-suite/hardware-guest"
chmod 0644 "$root/etc/polkit-1/rules.d/50-bench-disks.rules" "$root/etc/polkit-1/rules.d/50-bench-network.rules"
chroot "$root" chown polkitd:root /etc/polkit-1/rules.d
chmod 0700 "$root/etc/polkit-1/rules.d"
install -D -m 0644 "$here/../assets/icons/bench-suite.svg" \
    "$root/usr/share/icons/hicolor/scalable/apps/bench-suite.svg"
chroot "$root" gtk-update-icon-cache -q -f /usr/share/icons/hicolor 2>/dev/null || true
chroot "$root" useradd --create-home --shell /bin/bash --comment "bench suite" bench
chroot "$root" passwd --lock bench
chroot "$root" passwd --lock root
chroot "$root" systemctl enable greetd.service bench-grow-data.service bench-report.service NetworkManager.service bluetooth.service
chroot "$root" systemctl --global enable bench-disks.service pipewire.socket pipewire-pulse.socket wireplumber.service
chroot "$root" systemctl set-default graphical.target
chroot "$root" systemctl mask seatd.service getty@tty1.service 2>/dev/null || true
echo bench >"$root/etc/hostname"
: >"$root/etc/machine-id"
printf '%s\n' "version = \"$suite_tag\"" >>"$root/etc/bench-suite/image.toml"
if [ $signed = 1 ]; then
    install -D -m 0644 "$keys/sb.der" "$root/usr/share/bench-suite/secureboot/bench-suite.der"
fi
for forbidden in sudo openssh-server; do
    if chroot "$root" dpkg -s "$forbidden" >/dev/null 2>&1; then
        echo "$forbidden must not be in the image" >&2
        exit 1
    fi
done

say "initrd"
kver=$(basename "$(find "$root/usr/lib/modules" -mindepth 1 -maxdepth 1 -type d | sort | tail -n1)")
chroot "$root" dracut --force --no-hostonly --kver "$kver" /tmp/initrd.img
mv "$root/tmp/initrd.img" "$work/initrd.img"
cp "$root/boot/vmlinuz-$kver" "$work/vmlinuz"
rm -rf "${root:?}/boot"/* "$root/var/cache/apt"/*.bin "$root/var/lib/apt/lists"/*

say "uki"
mkdir -p "$esp/EFI/BOOT" "$esp/EFI/Linux" "$esp/loader"
install -m 0644 "$root/usr/lib/shim/shimx64.efi.signed" "$esp/EFI/BOOT/BOOTX64.EFI"
install -m 0644 "$root/usr/lib/shim/mmx64.efi.signed" "$esp/EFI/BOOT/mmx64.efi"
sdboot=$root/usr/lib/systemd/boot/efi/systemd-bootx64.efi
uki=$esp/EFI/Linux/bench-suite-$suite_tag.efi
sign_uki=()
if [ $signed = 1 ]; then
    sbsign --key "$keys/sb.key" --cert "$keys/sb.crt" --output "$esp/EFI/BOOT/grubx64.efi" "$sdboot"
    install -m 0644 "$keys/sb.der" "$esp/EFI/BOOT/bench-suite.der"
    sign_uki=(--signtool=sbsign --secureboot-private-key="$keys/sb.key" --secureboot-certificate="$keys/sb.crt")
else
    install -m 0644 "$sdboot" "$esp/EFI/BOOT/grubx64.efi"
fi
printf 'timeout 3\nconsole-mode keep\n' >"$esp/loader/loader.conf"
cmdline="ro rootfstype=squashfs systemd.volatile=overlay console=tty1 console=ttyS0 quiet loglevel=3 systemd.show_status=error"
nvidia_mods=nvidia,nvidia_drm,nvidia_modeset,nvidia_uvm,nvidia_peermem
ukify build \
    --profile="$(printf 'TITLE=Bench Suite (Safe graphics)\nID=safe')" \
    --cmdline="$cmdline bench.graphics=safe module_blacklist=$nvidia_mods" \
    --output="$work/profile-safe.efi"
ukify build \
    --linux="$work/vmlinuz" \
    --initrd="$work/initrd.img" \
    --profile="$(printf 'TITLE=Bench Suite\nID=default')" \
    --cmdline="$cmdline bench.graphics=default module_blacklist=nouveau,nova_core" \
    --os-release="@$root/usr/lib/os-release" \
    --uname="$kver" \
    --join-profile="$work/profile-safe.efi" \
    "${sign_uki[@]}" \
    --output="$uki"
ukify inspect "$uki" | grep -A3 -E '^\.(profile|cmdline)'
if [ $signed = 1 ]; then
    for f in "$esp/EFI/BOOT/grubx64.efi" "$uki"; do
        sbverify --cert "$keys/sb.crt" "$f"
    done
    say "secure boot: shim, systemd-boot and the UKI are signed; users enrol EFI/BOOT/bench-suite.der once"
else
    say "secure boot: UNSIGNED image, Secure Boot must be off in the firmware to boot it"
fi

say "data"
bench_uid=$(chroot "$root" id -u bench)
bench_gid=$(chroot "$root" id -g bench)
mkdir -p "$work/data/home" "$work/data/NetworkManager" "$work/data/bluetooth" "$work/data/disks"
cp -a "$root/home/bench/." "$work/data/home/"
chown -R "$bench_uid:$bench_gid" "$work/data/home" "$work/data/disks"
ln -s disks/disks.toml "$work/data/disks.toml"
chmod 0700 "$work/data/NetworkManager" "$work/data/bluetooth"

say "disk"
rm -f "$out/bench-suite-usb.img"
systemd-repart --empty=create --size=auto --offline=yes --dry-run=no \
    --definitions="$here/repart.d" --root="$work" \
    "$out/bench-suite-usb.img"

say "sizes"
{
    printf 'uki %s\n' "$(stat -c %s "$esp/EFI/Linux/bench-suite-$suite_tag.efi")"
    printf 'rootfs %s\n' "$(du -sb "$root" | cut -f1)"
    printf 'seed %s\n' "$(du -sb "$seed" | cut -f1)"
    printf 'image %s\n' "$(stat -c %s "$out/bench-suite-usb.img")"
    sfdisk -l "$out/bench-suite-usb.img" | grep '^'"$out"'/bench-suite-usb.img[0-9]' | awk '{ print "partition", $1, $4 * 512 }'
} | tee "$out/sizes.txt"
say "done: $out/bench-suite-usb.img"
