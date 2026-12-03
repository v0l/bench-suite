#!/usr/bin/env bash
set -euo pipefail

export DEBIAN_FRONTEND=noninteractive
apt-get update
apt-get install -y --no-install-recommends mmdebstrap systemd-ukify systemd-repart \
    systemd-boot-efi squashfs-tools dosfstools mtools curl ca-certificates zstd \
    qemu-system-x86 ovmf bc python3 python3-pil tesseract-ocr fdisk e2fsprogs xz-utils sbsigntool openssl \
    git gh jq "$@"
