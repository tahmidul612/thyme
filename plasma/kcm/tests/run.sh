#!/usr/bin/env bash
# Build kcm_thyme and test it offscreen on a private bus against a mock daemon,
# and then against the real thymed, if it has been built.
# usage: plasma/kcm/tests/run.sh [RENDERS_DIR]
# With RENDERS_DIR it also saves a picture of every page.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
kcm="$(dirname "$here")"
root="$(dirname "$(dirname "$kcm")")"
build="$root/plasma/build/kcm"
thymed="${THYMED:-$root/target/debug/thymed}"

if [[ "${1:-}" != --inside ]]; then
    for tool in cmake c++; do
        command -v "$tool" >/dev/null || { echo "kcm: skipped (no $tool)"; exit 0; }
    done
    log="$(mktemp)"
    trap 'rm -f "$log"' EXIT
    if ! cmake -S "$kcm" -B "$build" -DCMAKE_BUILD_TYPE=Release -DBUILD_TESTING=ON >"$log" 2>&1; then
        # Not installed is fine here; a mistake of ours is not.
        if grep -qE 'Could not find a package configuration file|Could NOT find' "$log"; then
            echo "kcm: skipped (KDE's development files are not installed)"
            exit 0
        fi
        cat "$log"
        exit 1
    fi
    cmake --build "$build" --parallel "${CARGO_BUILD_JOBS:-4}" >"$log" 2>&1 || { cat "$log"; exit 1; }
    renders="${1:+$(mkdir -p "$1" && cd "$1" && pwd)}"
    # Nothing here may read or write the user's own settings or show a window.
    home="$(mktemp -d)"
    trap 'rm -rf "$home" "$log"' EXIT
    inside() { # mock|real
        local h="$home/$1"
        mkdir "$h"
        env -u WAYLAND_DISPLAY -u DISPLAY HOME="$h" XDG_CONFIG_HOME="$h/config" XDG_CACHE_HOME="$h/cache" \
            XDG_DATA_HOME="$h/data" XDG_STATE_HOME="$h/state" KCM_RENDERS="$renders" LC_ALL=C.UTF-8 LANGUAGE= \
            dbus-run-session --config-file="$root/scripts/test-bus.conf" -- "$0" --inside "$1"
    }
    inside mock
    if [[ -x "$thymed" ]]; then
        inside real
    else
        echo "kcm: skipped the real daemon (build thymed first, or set THYMED)"
    fi
    exit
fi

tests=()
if [[ "$2" == mock ]]; then
    coproc daemon { exec python3 -I "$here/mock_settings.py"; }
    read -r -t 10 _ <&"${daemon[0]}"
    pid="${daemon_PID:?}"
else
    export KCM_REAL_CONFIG="$XDG_CONFIG_HOME/thyme/config.toml"
    mkdir -p "${KCM_REAL_CONFIG%/*}"
    printf '%s\n' '# mine' '[lock]' 'titles = true # for now' '' '[[accounts]]' \
        'id = "ics-family"' 'kind = "ics"' 'name = "Family"' >"$KCM_REAL_CONFIG"
    "$thymed" --no-logind 2>"$HOME/log" &
    pid=$!
    for _ in {1..100}; do
        busctl --user --address="$DBUS_SESSION_BUS_ADDRESS" status io.github.tahmidul612.Thyme >/dev/null 2>&1 && break
        sleep 0.05
    done
    tests=(worksWithTheRealDaemon)
fi
trap 'kill "$pid" 2>/dev/null || true' EXIT
export QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software QT_QUICK_CONTROLS_STYLE=org.kde.desktop
export QT_FORCE_STDERR_LOGGING=1 QT_NO_XDG_DESKTOP_PORTAL=1
export KCM_PLUGIN="$build/bin/plasma/kcms/systemsettings/kcm_thyme.so"
timeout 120 "$build/bin/kcm_thyme_test" "${tests[@]}"
