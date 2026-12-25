#!/usr/bin/env bash
# scripts/install-plasma-dev.sh in a temporary HOME: installs, upgrades, and
# removes exactly what it installed. Works on a copy of the tree, to
# try a changed mark.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
command -v kpackagetool6 >/dev/null || { echo "install: skipped (no kpackagetool6)"; exit 0; }
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/src/docs/design" "$tmp/home"
cp -r "$root/scripts" "$tmp/src/"
cp -r "$root/docs/design/brand" "$tmp/src/docs/design/"
mkdir "$tmp/src/plasma"
cp -r "$root"/plasma/{kcm,common,desktop,plasmoid,lockscreen,stage.sh,glyphs.py} "$tmp/src/plasma/"
export HOME="$tmp/home" QT_QPA_PLATFORM=offscreen
unset DBUS_SESSION_BUS_ADDRESS XDG_DATA_HOME XDG_CONFIG_HOME XDG_CACHE_HOME XDG_STATE_HOME
data="$HOME/.local/share"
run() { "$tmp/src/scripts/install-plasma-dev.sh" "$@" >"$tmp/log" 2>&1 || { cat "$tmp/log"; fail "exit status of: $*"; }; }
fail() { echo "FAIL: $*"; exit 1; }
icon="icons/hicolor/scalable/apps/io.github.tahmidul612.thyme.svg"
small="icons/hicolor/16x16/apps/io.github.tahmidul612.thyme.svg"

# A folder and a neighbour that were there before.
mkdir -p "$data/icons/hicolor/scalable/apps"
echo other >"$data/icons/hicolor/scalable/apps/other.svg"
before="$(cd "$data" && find . | LC_ALL=C sort)"

run
[[ -f "$data/$icon" && -f "$data/$small" ]] || fail "icons not installed"
id=io.github.tahmidul612.thyme
bell="icons/hicolor/symbolic/apps/$id-notification-symbolic.svg"
[[ -f "$data/$bell" ]] || fail "notification icon not installed"
# What Plasma needs to list Thyme: a desktop file that isn't Hidden, and a
# notifyrc naming it, because NoDisplay desktop files alone are left out.
entry="$data/applications/$id.desktop"
rc="$data/knotifications6/$id.notifyrc"
grep -qx NoDisplay=true "$entry" || fail "the desktop file would show in menus"
! grep -qi '^Hidden=true' "$entry" || fail "Hidden desktop files are ignored"
grep -qx "DesktopEntry=$id" "$rc" || fail "the notifyrc does not name the desktop file"
grep -qF "\"$id\"" "$root/crates/thyme-model/src/ids.rs" || fail "$id is not the daemon's APP_ID"
if command -v desktop-file-validate >/dev/null; then
    desktop-file-validate "$entry" || fail "invalid desktop file"
fi
for pkg in clock lock; do
    meta="$(find "$data/plasma" -path "*thyme.$pkg/metadata.json")"
    grep -q '"Icon": "io.github.tahmidul612.thyme"' "$meta" || fail "$pkg does not name the installed icon"
done
# The settings page, where it can be built: found through its menu entry, and
# never by programs that don't ask, such as the lock screen.
page="$data/applications/$id.settings.desktop"
if [[ -f "$data/thyme/qt-plugins/plasma/kcms/systemsettings/kcm_thyme.so" ]]; then
    line="$(sed -n 's/^Exec=env \(QT_PLUGIN_PATH=[^ ]*\) kcmshell6 kcm_thyme$/\1/p' "$page")"
    [[ -n "$line" ]] || fail "unexpected Exec line in $page"
    if command -v kcmshell6 >/dev/null; then
        list() { dbus-run-session --config-file="$root/scripts/test-bus.conf" -- env "$@" kcmshell6 --list 2>/dev/null; }
        list "$line" | grep -c '^kcm_thyme ' >/dev/null || fail "kcmshell6 does not find the settings page"
        ! list -u QT_PLUGIN_PATH | grep -c '^kcm_thyme ' >/dev/null || [[ -f /usr/lib/qt6/plugins/plasma/kcms/systemsettings/kcm_thyme.so ]] || fail "the page is found without its path"
    fi
elif ! grep -q 'settings page left out (it needs' "$tmp/log"; then
    cat "$tmp/log"
    fail "the settings page is neither installed nor explained"
fi
run # upgrade
echo '<svg xmlns="http://www.w3.org/2000/svg"/>' >"$tmp/src/docs/design/brand/icons/hicolor/scalable/apps/io.github.tahmidul612.thyme.svg"
run # a rebrand replaces our own file
grep -q 'svg"/>' "$data/$icon" || fail "a new mark did not replace the old one"
run --uninstall
left="$(cd "$data" && find . -not -path './plasma*' | LC_ALL=C sort)"
[[ "$left" == "$before" ]] || fail "uninstall left or took something: $(diff <(echo "$before") <(echo "$left"))"
[[ -z "$(find "$data" -path '*thyme*')" ]] || fail "packages left behind: $(find "$data" -path '*thyme*')"

# Files the user put there or changed stay.
mkdir -p "$(dirname "$data/$small")"
echo mine >"$data/$small"
run
grep -qx mine "$data/$small" || fail "overwrote the user's icon"
echo edited >"$data/$icon"
echo "# edited" >>"$entry"
run --remove
grep -qx mine "$data/$small" || fail "removed the user's icon"
grep -qx edited "$data/$icon" || fail "removed an icon the user had changed"
grep -qx "# edited" "$entry" || fail "removed a desktop file the user had changed"
[[ ! -e "$rc" && ! -e "$data/$bell" ]] || fail "left the notifyrc or the notification icon"
echo "install: ok"
