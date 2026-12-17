#!/usr/bin/env bash
set -u

table="${1:-$(dirname "$0")/../docs/packaging.md}"
apt_base="${APT_BASE:-https://apt.v0l.io/dists/stable/main}"
aur_rpc="${AUR_RPC:-https://aur.archlinux.org/rpc/v5/info}"

packages=""
for arch in binary-amd64 binary-arm64; do
  index=$(curl -fsSL --max-time 60 "$apt_base/$arch/Packages") || {
    echo "cannot fetch $apt_base/$arch/Packages" >&2
    exit 2
  }
  packages+=$'\n'"$index"
done
apt_names=$(printf '%s\n' "$packages" | sed -n 's/^Package: //p' | sort -u)

differs=0
while IFS='|' read -r _ tool apt_pkg aur_pkg _ apt_col aur_col _; do
  tool=$(echo "$tool" | xargs)
  apt_pkg=$(echo "$apt_pkg" | xargs)
  aur_pkg=$(echo "$aur_pkg" | xargs)
  apt_col=$(echo "$apt_col" | xargs)
  aur_col=$(echo "$aur_col" | xargs)

  if grep -qx -- "$apt_pkg" <<<"$apt_names"; then apt_live=published; else apt_live="not published"; fi
  reply=$(curl -fsSL --max-time 60 -G --data-urlencode "arg[]=$aur_pkg" "$aur_rpc") || {
    echo "cannot query AUR for $aur_pkg" >&2
    exit 2
  }
  if grep -q '"resultcount":1' <<<"$reply"; then aur_live=published; else aur_live="not published"; fi

  [ "$apt_col" = "$apt_live" ] || { echo "$tool: apt table '$apt_col', live '$apt_live'"; differs=1; }
  [ "$aur_col" = "$aur_live" ] || { echo "$tool: AUR table '$aur_col', live '$aur_live'"; differs=1; }
done < <(grep -E '^\| .* \| (not published|published) \| (not published|published) \|$' "$table")

exit "$differs"
