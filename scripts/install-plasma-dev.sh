#!/usr/bin/env bash
# Install or upgrade the Thyme Plasma packages for the current user (development).
#
#   scripts/install-plasma-dev.sh            install or upgrade both packages
#   scripts/install-plasma-dev.sh --remove   uninstall both
#
# It only places packages under ~/.local/share/plasma. It never edits your
# panel layout or kscreenlockerrc; it prints how to turn each part on.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
build="$root/plasma/build"
applet=io.github.tahmidul612.thyme.clock
lock=io.github.tahmidul612.thyme.lock

command -v kpackagetool6 >/dev/null || { echo "kpackagetool6 not found (install kpackage)" >&2; exit 1; }

installed() { # type id
    kpackagetool6 -t "$1" --list 2>/dev/null | grep -qx "$2"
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

if [[ "${1:-}" == "--remove" ]]; then
    for pair in "Plasma/Applet $applet" "Plasma/Wallpaper $lock"; do
        read -r type id <<<"$pair"
        if installed "$type" "$id"; then
            kpackagetool6 -t "$type" --remove "$id" >/dev/null && echo "removed $id"
        fi
    done
    exit 0
fi

"$root/scripts/check-lockscreen.sh"
"$root/plasma/stage.sh" "$build" >/dev/null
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
             Try it without locking:  plasma/dev/greeter-smoke.sh
EOF
