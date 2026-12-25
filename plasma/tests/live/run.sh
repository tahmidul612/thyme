#!/usr/bin/env bash
# The real D-Bus clients against a daemon on a private bus.
# usage: plasma/tests/live/run.sh TEST.qml [DAEMON ARG...]   (default daemon: the mock)
# Run plasma/stage.sh first (plasma/tests/run.sh does).
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../../.." && pwd)"
test="$1"
shift
[[ $# -gt 0 ]] || set -- python3 -I "$root/plasma/dev/mock_thymed.py" --quiet

if [[ -z "${THYME_LIVE_BUS:-}" ]]; then
    tmp="$(mktemp -d)"
    trap 'rm -rf "$tmp"' EXIT
    mkdir -p "$tmp"/{config,cache,data,state}
    THYME_LIVE_BUS=1 HOME="$tmp" XDG_CONFIG_HOME="$tmp/config" XDG_CACHE_HOME="$tmp/cache" \
        XDG_DATA_HOME="$tmp/data" XDG_STATE_HOME="$tmp/state" \
        dbus-run-session --config-file="$root/scripts/test-bus.conf" -- "$here/run.sh" "$test" "$@"
    exit
fi

"$@" >/dev/null 2>"$HOME/daemon.log" &
daemon=$!
status=0
QT_QPA_PLATFORM=offscreen QML_XHR_ALLOW_FILE_READ=1 QT_FORCE_STDERR_LOGGING=1 QT_NO_XDG_DESKTOP_PORTAL=1 \
    timeout 90 /usr/lib/qt6/bin/qmltestrunner -input "$here/$test" || status=$?
kill "$daemon" 2>/dev/null || true
[[ "$status" -eq 0 ]] || cat "$HOME/daemon.log" >&2
exit "$status"
