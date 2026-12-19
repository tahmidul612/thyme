#!/usr/bin/env bash
# Assemble the installable KPackages: each package tree plus plasma/common.
# usage: plasma/stage.sh [OUT]   (default: plasma/build)
# Writes OUT/io.github.tahmidul612.thyme.clock and OUT/io.github.tahmidul612.thyme.lock.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
out="${1:-$here/build}"
mkdir -p "$out"

stage() { # src-dir package-id
    local src="$here/$1" dst="$out/$2"
    rm -rf "$dst"
    cp -r "$src" "$dst"
    cp "$here/common/Ids.js" "$dst/contents/ui/Ids.js"
    mkdir -p "$dst/contents/fonts"
    cp "$here/common/fonts/BricolageGrotesque.ttf" "$here/common/fonts/OFL.txt" "$dst/contents/fonts/"
}

stage plasmoid io.github.tahmidul612.thyme.clock
stage lockscreen io.github.tahmidul612.thyme.lock
echo "$out"
