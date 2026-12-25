#!/usr/bin/env bash
# Install or upgrade the Thyme Plasma packages for the current user, from a source
# checkout or an unpacked release archive.
#
#   scripts/install-plasma-dev.sh              install or upgrade both packages
#   scripts/install-plasma-dev.sh --uninstall  remove both (--remove also works)
#
# From a source checkout it also builds the settings page (kcm_thyme) if CMake, a
# C++ compiler and KDE's development files are there, and adds "Thyme Settings"
# to the application menu.
#
# It places packages under ~/.local/share/plasma, Thyme's icons under
# ~/.local/share/icons/hicolor, and two files that list Thyme in Plasma's
# notification settings (applications/ and knotifications6/). It notes the files
# it wrote outside the packages in ~/.local/share/thyme/icons.manifest;
# uninstalling removes only those. It never edits your panel layout or kscreenlockerrc; it prints how to turn each part on.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
manifest="$data/thyme/icons.manifest"
# The release archive has the packages already staged here.
prebuilt="$root/plasma/packages"
applet=io.github.tahmidul612.thyme.clock
lock=io.github.tahmidul612.thyme.lock

usage() { sed -n '2,/^set /{/^#/s/^# \{0,1\}//p}' "$0"; }

mode=install
case "${1:-}" in
    "") ;;
    --remove | --uninstall) mode=remove ;;
    -h | --help) usage; exit 0 ;;
    *) echo "unknown option: $1" >&2; usage >&2; exit 2 ;;
esac

command -v kpackagetool6 >/dev/null || { echo "kpackagetool6 not found (install kpackage)" >&2; exit 1; }

installed() { # type id
    # Read the whole list first: `grep -q` stops at the match, and with
    # pipefail the lister's SIGPIPE would then read as "not installed".
    local list
    list="$(kpackagetool6 -t "$1" --list 2>/dev/null)" || true
    grep -qxF -- "$2" <<<"$list"
}

put() { # type id
    if installed "$1" "$2"; then
        kpackagetool6 -t "$1" --upgrade "$build/$2" >/dev/null
        echo "upgraded  $2 ($1)"
    else
        kpackagetool6 -t "$1" --install "$build/$2" >/dev/null
        echo "installed $2 ($1)"
    fi
}

hash_of() { sha256sum <"$1" | cut -d' ' -f1; }

# The manifest holds "file HASH PATH" and "dir PATH" lines, PATH relative to
# $data. A file that no longer has our hash was changed by someone else.
recorded() { # path -> the hash we recorded for it, or nothing
    [[ -f "$manifest" ]] || return 0
    awk -v p="$1" '$1 == "file" && substr($0, length($1 $2) + 3) == p { print $2 }' "$manifest"
}

make_dir() { # path relative to $data: create it and its parents, noting new ones
    [[ -d "$data/$1" ]] && return 0
    [[ "$1" == */* ]] && make_dir "${1%/*}"
    mkdir -p "$data/$1"
    echo "dir $1" >>"$manifest"
}

# The settings page is a compiled plugin, and Qt looks for those only in the
# system's folder and in $QT_PLUGIN_PATH. Setting that for the whole session would
# also reach the lock screen's process, so the menu entry sets it for itself.
settings_dir=thyme/qt-plugins
settings_plugin=$settings_dir/plasma/kcms/systemsettings/kcm_thyme.so
settings_entry=applications/io.github.tahmidul612.thyme.settings.desktop

add_settings_page() {
    local out log dir="$data/$settings_dir"
    [[ -d "$root/plasma/kcm" ]] || return 0
    if ! command -v cmake >/dev/null || ! command -v c++ >/dev/null; then
        echo "settings page left out (it needs cmake and a C++ compiler)"
        return 0
    fi
    out="$build/kcm" log="$build/kcm.log"
    if ! cmake -S "$root/plasma/kcm" -B "$out" -DCMAKE_BUILD_TYPE=Release -DBUILD_TESTING=OFF >"$log" 2>&1; then
        echo "settings page left out (it needs extra-cmake-modules and the development files of Qt 6, KI18n and KCMUtils)"
        return 0
    fi
    if ! cmake --build "$out" --parallel 4 >>"$log" 2>&1; then
        tail -n 20 "$log" >&2
        echo "settings page left out (it did not build, see above)" >&2
        return 0
    fi
    install -Dm644 "$out/bin/plasma/kcms/systemsettings/kcm_thyme.so" "$build/share/$settings_plugin"
    if [[ "$dir" == *[!A-Za-z0-9/._-]* ]]; then
        echo "no menu entry for the settings page: $dir has unusual characters" >&2
        return 0
    fi
    cat >"$build/share/$settings_entry" <<ENTRY
[Desktop Entry]
Type=Application
Name=Thyme Settings
Comment=Accounts, lock screen, notifications and ranking
Exec=env QT_PLUGIN_PATH=$dir kcmshell6 kcm_thyme
Icon=io.github.tahmidul612.thyme
Categories=Settings;
OnlyShowIn=KDE;
ENTRY
}

put_files() {
    local src to old kept=0
    mkdir -p "${manifest%/*}"
    touch "$manifest"
    while IFS= read -r to; do
        src="$build/share/$to"
        old="$(recorded "$to")"
        if [[ -e "$data/$to" ]] && ! cmp -s "$src" "$data/$to" && [[ "$(hash_of "$data/$to")" != "$old" ]]; then
            echo "kept your own $data/$to" >&2
            kept=1
            continue
        fi
        # Already there and identical, but not ours: leave it out of the manifest.
        [[ -e "$data/$to" && -z "$old" ]] && continue
        make_dir "${to%/*}"
        install -m644 "$src" "$data/$to"
        grep -vF -- " $to" "$manifest" >"$manifest.new" || true
        echo "file $(hash_of "$src") $to" >>"$manifest.new"
        mv "$manifest.new" "$manifest"
    done < <(cd "$build/share" && find . -type f -printf '%P\n' | LC_ALL=C sort)
    touch -c "$data/icons/hicolor" # tells icon loaders to look again
    [[ "$kept" == 1 ]] || echo "installed icons and notification settings entry"
}

remove_files() {
    local kind rest hash path
    [[ -f "$manifest" ]] || return 0
    while read -r kind rest; do
        [[ "$kind" == file ]] || continue
        read -r hash path <<<"$rest"
        [[ -e "$data/$path" ]] || continue
        if [[ "$(hash_of "$data/$path")" == "$hash" ]]; then
            rm -f -- "$data/$path"
        else
            echo "kept $data/$path (changed since it was installed)" >&2
        fi
    done <"$manifest"
    # Deepest first; a folder that holds anything else stays.
    awk '$1 == "dir" { print substr($0, 5) }' "$manifest" | sort -r | while read -r path; do
        rmdir -- "$data/$path" 2>/dev/null || true
    done
    rm -f -- "$manifest"
    rmdir -- "${manifest%/*}" 2>/dev/null || true
    touch -c "$data/icons/hicolor"
    echo "icons and notification settings entry removed"
}

if [[ "$mode" == remove ]]; then
    for pair in "Plasma/Applet $applet" "Plasma/Wallpaper $lock"; do
        read -r type id <<<"$pair"
        if installed "$type" "$id"; then
            kpackagetool6 -t "$type" --remove "$id" >/dev/null
            echo "removed $id"
        fi
    done
    remove_files
    echo "If the lock screen used \"Thyme lock screen\", pick another wallpaper type in"
    echo "System Settings → Screen Locking → Appearance; the panel drops the widget itself."
    exit 0
fi

if [[ -d "$prebuilt" ]]; then
    build="$prebuilt"
else
    "$root/scripts/check-lockscreen.sh"
    # A folder of its own, so a test run using plasma/build is never disturbed.
    build="$(mktemp -d)"
    trap 'rm -rf "$build"' EXIT
    "$root/plasma/stage.sh" --themed-icon "$build" >/dev/null
    "$root/scripts/check-lockscreen.sh" "$build/$lock" >/dev/null
    add_settings_page
fi
put_files
put Plasma/Applet "$applet"
put Plasma/Wallpaper "$lock"

cat <<EOF

Next steps (nothing below was changed for you):

  Daemon     systemctl --user start thymed      (or, to try it: thymed --demo)

  Widget     Right-click the panel or desktop → Add Widgets… → "Thyme".
             Preview it in a window:  plasmawindowed $applet
             After an upgrade, restart plasmashell to reload QML:
                 systemctl --user restart plasma-plasmashell

  Lock       System Settings → Screen Locking → Appearance → Configure…
             → Wallpaper type: "Thyme lock screen".
             Or set it in ~/.config/kscreenlockerrc yourself:
                 [Greeter]
                 WallpaperPlugin=$lock
EOF
if [[ -f "$data/$settings_plugin" ]]; then
    echo "
  Settings   \"Thyme Settings\" in the application menu, or:
                 QT_PLUGIN_PATH=$data/$settings_dir kcmshell6 kcm_thyme
             System Settings itself only lists it when a package installs it."
fi
[[ -d "$prebuilt" ]] || echo "             Try it without locking:  plasma/dev/greeter-smoke.sh"
