#!/usr/bin/env bash
set -euo pipefail

file=$1
limit=${MAX_BYTES:-1932735283}
size=$(stat -c %s "$file")
gib() { awk -v b="$1" 'BEGIN { printf "%.2f", b / 1073741824 }'; }
if [ "$size" -gt "$limit" ]; then
    echo "::error::$(basename "$file") is $size bytes ($(gib "$size") GiB), above the $limit byte ($(gib "$limit") GiB) limit that keeps it under GitHub's 2 GiB asset size" >&2
    exit 1
fi
echo "$(basename "$file") is $size bytes ($(gib "$size") GiB), under the $(gib "$limit") GiB limit"
