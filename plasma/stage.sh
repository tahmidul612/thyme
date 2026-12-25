#!/usr/bin/env bash
# Assemble the installable KPackages: each package tree plus plasma/common and
# the brand files.
# usage: plasma/stage.sh [--themed-icon] [OUT]   (default OUT: plasma/build)
#   --themed-icon  name Thyme's own icon in metadata.json. Only for installs that
#                  also put it in the icon theme; otherwise a stock icon is named,
#                  so the package never shows a missing icon.
# Writes OUT/io.github.tahmidul612.thyme.clock, OUT/io.github.tahmidul612.thyme.lock, and
# OUT/share: the files that go beside the packages, under the user's data folder
# (icons, and the entry in Plasma's notification settings).
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
# The only place the packages take brand files from: swap the folder to rebrand.
brand="$(dirname "$here")/docs/design/brand"
icon=io.github.tahmidul612.thyme

themed=0
if [[ "${1:-}" == --themed-icon ]]; then
    themed=1
    shift
fi
out="${1:-$here/build}"
mkdir -p "$out"

stage() { # src-dir package-id
    local src="$here/$1" dst="$out/$2"
    rm -rf "$dst"
    cp -r "$src" "$dst"
    cp "$here/common/Ids.js" "$dst/contents/ui/Ids.js"
    mkdir -p "$dst/contents/fonts" "$dst/contents/images"
    cp "$here/common/fonts/BricolageGrotesque.ttf" "$here/common/fonts/OFL.txt" "$dst/contents/fonts/"
    if [[ "$themed" == 1 ]]; then
        sed -i -E "s/(\"Icon\": *\")[^\"]*/\1$icon/" "$dst/metadata.json"
        grep -qF "\"$icon\"" "$dst/metadata.json"
    fi
}

stage plasmoid io.github.tahmidul612.thyme.clock
clock="$out/io.github.tahmidul612.thyme.clock/contents"
python3 -I "$here/glyphs.py" "$brand/glyphs" "$clock/ui/Glyphs.js" settings offline secrets-locked snooze
cp "$brand"/illustrations/{getting-started,nothing-left,offline}-{paper,walnut}.svg "$clock/images/"
# The widget explorer's picture; KPackage looks for it here, not in images/.
cp "$brand/previews/plasmoid-512.png" "$clock/screenshot.png"

stage lockscreen io.github.tahmidul612.thyme.lock
# Passive files for stores and pickers. No QML may load them (check-lockscreen.sh).
cp "$brand"/previews/{lock-preview-1920x1080,lock-thumbnail-400x250}.png \
    "$out/io.github.tahmidul612.thyme.lock/contents/images/"

share="$out/share"
rm -rf "$share"
for dir in 16x16 22x22 24x24 32x32 scalable; do
    install -Dm644 "$brand/icons/hicolor/$dir/apps/$icon.svg" "$share/icons/hicolor/$dir/apps/$icon.svg"
done
symbolic="$share/icons/hicolor/symbolic/apps"
install -Dm644 "$brand/icons/hicolor/symbolic/apps/$icon-symbolic.svg" "$symbolic/$icon-symbolic.svg"
install -Dm644 "$brand/icons/plasma/$icon-notification-symbolic.svg" "$symbolic/$icon-notification-symbolic.svg"
install -Dm644 "$here/desktop/$icon.desktop" "$share/applications/$icon.desktop"
install -Dm644 "$here/desktop/$icon.notifyrc" "$share/knotifications6/$icon.notifyrc"
echo "$out"
