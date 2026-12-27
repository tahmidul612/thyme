#!/usr/bin/env bash
# The release, end to end and offline: runs the packaging and notes steps of
# .github/workflows/release.yml as written, then the commands from the notes
# themselves, for a first install, an upgrade and an uninstall.
#
# `systemctl` is a stub that only logs and there is no session bus, so nothing
# reaches the real desktop or daemon.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
command -v kpackagetool6 >/dev/null || { echo "release: skipped (no kpackagetool6)"; exit 0; }
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
fail() { echo "FAIL: $*"; exit 1; }

export HOME="$tmp/home" QT_QPA_PLATFORM=offscreen
unset DBUS_SESSION_BUS_ADDRESS XDG_RUNTIME_DIR XDG_BIN_HOME XDG_DATA_HOME XDG_CONFIG_HOME XDG_CACHE_HOME XDG_STATE_HOME
mkdir -p "$tmp/bin" "$HOME" "$tmp/src/target/release" "$tmp/src/docs/design"
export SYSTEMCTL_LOG="$tmp/systemctl.log"
cat >"$tmp/bin/systemctl" <<'STUB'
#!/bin/sh
echo "$*" >>"$SYSTEMCTL_LOG"
STUB
if ! command -v zip >/dev/null; then # `zip -qr OUT .`
    cat >"$tmp/bin/zip" <<'STUB'
#!/bin/sh
exec python3 -m zipfile -c "$2" *
STUB
fi
chmod +x "$tmp"/bin/*
export PATH="$tmp/bin:$PATH"
[[ "$(command -v systemctl)" == "$tmp/bin/systemctl" ]] || fail "the systemctl stub is not in front"

# A copy of the tree with stand-ins for the binaries.
cd "$tmp/src"
cp -r "$root"/{scripts,packaging,LICENSE,README.md} .
cp -r "$root/docs/design/brand" docs/design/
mkdir plasma
cp -r "$root"/plasma/{common,desktop,plasmoid,lockscreen,stage.sh,glyphs.py} plasma/
version="$(sed -n 's/.*"Version": "\(.*\)".*/\1/p' plasma/plasmoid/metadata.json)"
printf '# Changelog\n\n## [%s]\n\n- A change.\n\n## [0.0.1]\n\n- Old.\n' "$version" >CHANGELOG.md
printf '#!/bin/sh\necho new\n' | tee target/release/thymed >target/release/thyme
chmod +x target/release/*

step() { # NAME -> the `run: |` block of that workflow step
    python3 -I - "$root/.github/workflows/release.yml" "$1" <<'PY'
import sys, textwrap
lines = open(sys.argv[1], encoding="utf-8").read().split("\n")
i = lines.index(next(l for l in lines if l.strip() == f"- name: {sys.argv[2]}"))
i = next(k for k in range(i, len(lines)) if lines[k].strip() == "run: |")
indent = len(lines[i]) - len(lines[i].lstrip())
body = []
for l in lines[i + 1:]:
    if l.strip() and len(l) - len(l.lstrip()) <= indent:
        break
    body.append(l)
print(textwrap.dedent("\n".join(body)))
PY
}
block() { # HEADING N -> the Nth sh block under that heading of the notes
    awk -v h="$1" -v n="$2" '
        /^##/ { on = ($0 ~ "^#+ " h "$") }
        on && /^```sh$/ { c++; if (c == n) { p = 1; next } }
        /^```$/ { p = 0 }
        p' "$tmp/src/notes.md"
}
follow() { # HEADING N: run that block, as a user would paste it
    local cmds
    cmds="$(block "$1" "$2")"
    [[ -n "$cmds" ]] || fail "no commands under '$1' ($2)"
    (cd "$downloads" && bash -e -c "$cmds") >"$tmp/log" 2>&1 || { cat "$tmp/log"; fail "'$1' ($2) failed"; }
}

arch="$(uname -m)"
TAG="v$version" ARCH="$arch" bash -eo pipefail -c "$(step Package)" >/dev/null
GITHUB_WORKSPACE="$PWD" bash -eo pipefail -c "$(step "Stage and zip")"
TAG="v$version" bash -eo pipefail -c "$(step "Release notes")"
grep -q '@VERSION@' notes.md && fail "a placeholder is left in the notes"
grep -q '^- Old' notes.md && fail "the notes quote an older version"

data="$HOME/.local/share"
clock="$data/plasma/plasmoids/io.github.tahmidul612.thyme.clock"
lock="$data/plasma/wallpapers/io.github.tahmidul612.thyme.lock"
app=io.github.tahmidul612.thyme
check_new() {
    for p in "$clock" "$lock"; do
        grep -q "\"Version\": \"$version\"" "$p/metadata.json" || fail "$1: $p is not version $version"
    done
}
check_extras() {
    for f in "icons/hicolor/scalable/apps/$app.svg" "icons/hicolor/symbolic/apps/$app-notification-symbolic.svg" \
        "applications/$app.desktop" "knotifications6/$app.notifyrc"; do
        [[ -f "$data/$f" ]] || fail "$1: $f is missing"
    done
    grep -q "\"Icon\": \"$app\"" "$clock/metadata.json" || fail "$1: the widget does not use the installed icon"
    [[ "$("$HOME/.local/bin/thymed")" == new ]] || fail "$1: the engine is not the new one"
    grep -qx -- '--user restart thymed.service' "$SYSTEMCTL_LOG" || fail "$1: the engine was not switched over"
}
download() { # a fresh folder with this release's files
    downloads="$tmp/$1"
    mkdir "$downloads"
    cp ./*.tar.gz ./*.plasmoid "$downloads/"
    : >"$SYSTEMCTL_LOG"
}

# First install.
download first
follow "Install or upgrade" 1
check_new first
check_extras first

# Uninstall, from the unpacked folder.
(cd "$downloads/thyme-$version-$arch-linux" && bash -e -c "$(block Uninstall 1)") >"$tmp/log" 2>&1 || { cat "$tmp/log"; fail "uninstall"; }
left="$(find "$HOME" -iname '*thyme*')"
[[ -z "$left" ]] || fail "uninstall left: $left"

# An older release, installed the way its notes said, its files still around.
old="$tmp/old"
mkdir "$old"
for id in clock lock; do
    cp -r "plasma-build/$app.$id" "$old/"
    sed -i "s/\"Version\": \".*\"/\"Version\": \"0.0.1\"/" "$old/$app.$id/metadata.json"
    echo old >"$old/$app.$id/contents/ui/Old.qml"
done
install_old() {
    kpackagetool6 -t Plasma/Applet -i "$old/$app.clock" >/dev/null
    kpackagetool6 -t Plasma/Wallpaper -i "$old/$app.lock" >/dev/null
}
install_old
mkdir -p "$HOME/.local/bin"
printf '#!/bin/sh\necho old\n' | tee "$HOME/.local/bin/thymed" >"$HOME/.local/bin/thyme"
download upgrade
mkdir "$downloads/thyme-0.0.1-$arch-linux"
cp "$downloads/thyme-$version-$arch-linux.tar.gz" "$downloads/thyme-0.0.1-$arch-linux.tar.gz"
follow "Install or upgrade" 1
check_new upgrade
check_extras upgrade
[[ ! -e "$clock/contents/ui/Old.qml" && ! -e "$lock/contents/ui/Old.qml" ]] || fail "old files left in the packages"
follow "Install or upgrade" 2
grep -qx -- '--user restart plasma-plasmashell' "$SYSTEMCTL_LOG" || fail "Plasma was not restarted"
(cd "$downloads/thyme-$version-$arch-linux" && bash -e -c "$(block Uninstall 1)") >/dev/null 2>&1

# The .plasmoid files alone: -i first, -u from an older version.
download zips
follow "Only the widget and lock screen" 1
check_new "zip install"
kpackagetool6 -t Plasma/Applet -r "$app.clock" >/dev/null
kpackagetool6 -t Plasma/Wallpaper -r "$app.lock" >/dev/null
install_old
follow "Only the widget and lock screen" 2
check_new "zip upgrade"
echo "release: ok"
