#!/usr/bin/env bash
set -euo pipefail

root=$1
out=$2
version=620.70.10
deb_version=$version-1
repo=https://developer.download.nvidia.com/compute/cuda/repos/debian13/x86_64
keyring_deb=cuda-keyring_1.1-1_all.deb
keyring_sum=d0d4ef986a44400f9db33c600ef33a985175e7cc63d805a10e1839c7a1e78f5f
share=/usr/share/bench-suite/nvidia

packages=(
    firmware-nvidia-gsp="$deb_version"
    nvidia-kernel-support="$deb_version"
    nvidia-modprobe="$deb_version"
    libcuda1="$deb_version"
    libnvidia-ptxjitcompiler1="$deb_version"
    libnvidia-gpucomp="$deb_version"
    libnvidia-pkcs11-openssl3="$deb_version"
    libnvidia-ml1="$deb_version"
    nvidia-vulkan-icd="$deb_version"
    libnvidia-rtcore="$deb_version"
    libnvidia-glvkspirv="$deb_version"
    libglx-nvidia0="$deb_version"
    libnvidia-glcore="$deb_version"
    nvidia-egl-icd="$deb_version"
    libegl-nvidia0="$deb_version"
    libnvidia-eglcore="$deb_version"
    libgles-nvidia2="$deb_version"
    libnvidia-allocator1="$deb_version"
    libnvidia-egl-gbm1=1.1.4-2
    libnvidia-egl-wayland21=1.0.2-1
)

say() { printf '[%(%H:%M:%S)T] nvidia: %s\n' -1 "$*"; }
in_root() { chroot "$root" env DEBIAN_FRONTEND=noninteractive "$@"; }
fail() { echo "nvidia: $*" >&2; exit 1; }

kver=$(basename "$(find "$root/usr/lib/modules" -mindepth 1 -maxdepth 1 -type d | sort | tail -n1)")
say "driver $version for kernel $kver"

rel=/tmp/nvidia-build
work=$root$rel
rm -rf "$work"
mkdir -p "$work"
curl -fsSL --retry 3 -o "$work/$keyring_deb" "$repo/$keyring_deb"
got=$(sha256sum "$work/$keyring_deb" | cut -d' ' -f1)
[ "$got" = "$keyring_sum" ] || fail "$keyring_deb: sha256 $got, want $keyring_sum"
dpkg-deb -x "$work/$keyring_deb" "$work/keyring"
install -m 0644 "$work/keyring/usr/share/keyrings/cuda-archive-keyring.gpg" "$root/usr/share/keyrings/nvidia-cuda.gpg"
echo "deb [signed-by=/usr/share/keyrings/nvidia-cuda.gpg] $repo/ /" >"$root/etc/apt/sources.list.d/nvidia.list"
in_root apt-get update -q

say "user space and firmware"
in_root apt-get install -y -q --no-install-recommends "${packages[@]}"
in_root sh -c "cd $rel && apt-get download nvidia-driver-cuda=$deb_version"
dpkg-deb -x "$work"/nvidia-driver-cuda_*.deb "$work/cuda"
install -m 0755 "$work/cuda/usr/bin/nvidia-smi" "$root/usr/bin/nvidia-smi"

say "build the open kernel modules"
in_root dpkg-query -W -f='${Package}\n' | sort >"$work/before"
in_root sh -c "cd $rel && apt-get download nvidia-kernel-open-dkms=$deb_version"
in_root apt-get install -y -q --no-install-recommends "linux-headers-$kver" make gcc g++ xz-utils
dpkg-deb -x "$work"/nvidia-kernel-open-dkms_*.deb "$work/dkms"
src=$rel/dkms/usr/src/nvidia-$version
mkdir -p "$root$share"
tar -C "$root$src/.." -cf - "nvidia-$version" | xz -T0 -9 >"$root$share/open-gpu-kernel-modules-$version.tar.xz"
in_root make -C "$src" -j"$(nproc)" KERNEL_UNAME="$kver" IGNORE_PREEMPT_RT_PRESENCE=1 IGNORE_XEN_PRESENCE=1 modules >"$work/make.log" 2>&1 ||
    { tail -n 60 "$work/make.log" >&2; fail "module build failed"; }
dest=/usr/lib/modules/$kver/updates/nvidia
mkdir -p "$root$dest"
for ko in "$root$src"/kernel-open/*.ko; do
    install -m 0644 "$ko" "$root$dest/"
    in_root strip --strip-debug "$dest/$(basename "$ko")"
done
if [ -n "${BENCH_SB_KEY_FILE:-}" ]; then
    say "sign the modules for Secure Boot"
    sign_file=$(cd "$root" && ls usr/lib/linux-kbuild-*/scripts/sign-file | head -n1)
    [ -n "$sign_file" ] || fail "no sign-file in linux-kbuild"
    install -m 0600 "$BENCH_SB_KEY_FILE" "$work/sb.key"
    trap 'rm -f "$work/sb.key"' EXIT
    install -m 0644 "$BENCH_SB_CERT_FILE" "$work/sb.crt"
    for ko in "$root$dest"/*.ko; do
        in_root "/$sign_file" sha256 "$rel/sb.key" "$rel/sb.crt" "$dest/$(basename "$ko")"
    done
    rm -f "$work/sb.key"
fi
ls -l "$root$dest"

say "keep the licence"
cp "$root/usr/share/doc/libcuda1/copyright" "$root$share/LICENSE"
printf 'driver %s\nkernel %s\nsource https://github.com/NVIDIA/open-gpu-kernel-modules/tree/%s\n' "$version" "$kver" "$version" >"$root$share/VERSION"
cp "$root$share/LICENSE" "$out/NVIDIA-LICENSE.txt"

say "remove the build tools"
in_root dpkg-query -W -f='${Package}\n' | sort >"$work/after"
mapfile -t added < <(comm -13 "$work/before" "$work/after")
in_root apt-get purge -y -q "${added[@]}"
rm -f "$root/etc/apt/sources.list.d/nvidia.list" "$root/usr/share/keyrings/nvidia-cuda.gpg"
in_root apt-get clean
rm -rf "$work"
in_root depmod -a "$kver"

say "check"
want=$(in_root modinfo -k "$kver" -F vermagic squashfs)
for mod in nvidia nvidia-modeset nvidia-drm nvidia-uvm; do
    got=$(in_root modinfo -k "$kver" -F vermagic "$mod")
    [ "$got" = "$want" ] || fail "$mod vermagic '$got', kernel '$want'"
    say "$mod vermagic $got"
    if [ -n "${BENCH_SB_KEY_FILE:-}" ]; then
        signer=$(in_root modinfo -k "$kver" -F signer "$mod")
        want_signer=$(openssl x509 -in "$BENCH_SB_CERT_FILE" -noout -subject -nameopt multiline | sed -n 's/^ *commonName *= //p')
        [ "$signer" = "$want_signer" ] || fail "$mod is signed by '$signer', want '$want_signer'"
        say "$mod signed by $signer"
    fi
done
modpath=$(in_root modinfo -k "$kver" -n nvidia)
[[ $modpath == */updates/nvidia/nvidia.ko ]] || fail "modprobe finds nvidia at $modpath, not the module built here"
say "nvidia resolves to $modpath"
in_root ldconfig
in_root ldconfig -p | grep -F 'libcuda.so.1 ' || fail "ldconfig has no libcuda.so.1"
for f in /usr/share/vulkan/icd.d/nvidia_icd.json /usr/share/glvnd/egl_vendor.d/10_nvidia.json \
    /usr/share/egl/egl_external_platform.d/15_nvidia_gbm.json /usr/lib/x86_64-linux-gnu/libGLX_nvidia.so.0 \
    /usr/bin/nvidia-smi "/usr/lib/firmware/nvidia/$version"; do
    [ -e "$root$f" ] || fail "$f is missing"
    say "present $f"
done
compgen -G "$root/usr/lib/firmware/nvidia/$version/gsp_*" >/dev/null || fail "no GSP firmware for $version"
if in_root ldd /usr/bin/nvidia-smi | grep 'not found'; then fail "nvidia-smi is missing a library"; fi
say "done"
