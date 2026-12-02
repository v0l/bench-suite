#!/usr/bin/env bash
# Rewrites usb/tools.lock from the newest GitHub release of each tool.
# Keeps the name, repo, bin and cli columns, refreshes the rest.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
lock="${LOCK:-$here/tools.lock}"
out=$(mktemp)
trap 'rm -f "$out"' EXIT

archive_sum() {
    curl -fsSL "https://github.com/$1/archive/refs/tags/$2.tar.gz" </dev/null | sha256sum | cut -d' ' -f1
}

pick_asset() {
    local name=$1 json=$2
    jq -r --arg n "$name" '
        [.assets[] | select(.name | endswith(".sha256") | not)] as $a
        | ($a | map(select(.name | endswith("x86_64-unknown-linux-gnu.tar.gz"))) | first)
          // ($a | map(select(.name | test("^" + $n + "-[0-9.]+-linux-x86_64$"))) | first)
        | if . == null then "" else .name + " " + (.digest | sub("^sha256:"; "")) end
    ' <<<"$json"
}

wanted_tag() {
    tr ' ' '\n' <<<"${PIN_TAGS:-}" | sed -n "s/^$1=//p" | head -n1
}

release_json() {
    local repo=$1 want=$2
    if [ -z "$want" ]; then
        gh release view -R "$repo" --json tagName,assets </dev/null
    else
        gh release view "$want" -R "$repo" --json tagName,assets </dev/null
    fi
}

grep '^#' "$lock" >"$out"
grep -v '^#' "$lock" | grep -v '^$' | while read -r name repo _tag bin cli _rest; do
    if ! json=$(release_json "$repo" "$(wanted_tag "$name")" 2>/dev/null); then
        echo "$name: no release" >&2
        printf '%s %s - %s %s - - - -\n' "$name" "$repo" "$bin" "$cli" >>"$out"
        continue
    fi
    tag=$(jq -r .tagName <<<"$json")
    read -r asset sum < <(pick_asset "$name" "$json")
    if [ -z "${asset:-}" ]; then
        echo "$name $tag: no Linux x86-64 asset" >&2
        exit 1
    fi
    src_name="$name-$tag-source.tar.gz"
    src_sum=$(jq -r --arg s "$src_name" '.assets[] | select(.name == $s) | .digest | sub("^sha256:"; "")' <<<"$json")
    if [ -n "$src_sum" ]; then
        source=$src_name
    else
        source=archive
        src_sum=$(archive_sum "$repo" "$tag")
    fi
    echo "$name $tag $asset" >&2
    printf '%s %s %s %s %s %s %s %s %s\n' "$name" "$repo" "$tag" "$bin" "$cli" "$asset" "$sum" "$source" "$src_sum" >>"$out"
done
column -t -o ' ' <(grep -v '^#' "$out") | cat <(grep '^#' "$out") - >"$lock"
