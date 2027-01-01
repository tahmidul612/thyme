#!/usr/bin/env bash
# Plasma front-end tests: invariant check, lint, and qmltestrunner suites.
# usage: plasma/tests/run.sh
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
plasma="$(dirname "$here")"
root="$(dirname "$plasma")"
qt=/usr/lib/qt6/bin
build="$plasma/build"

"$plasma/stage.sh" "$build" >/dev/null

# Broken-child variant: Agenda.qml with a missing import, for the fallback test.
rm -rf "$build/lock-broken"
cp -r "$build/io.github.tahmidul612.thyme.lock" "$build/lock-broken"
printf 'import QtQuick\nimport org.thyme.does.not.exist\nItem { property bool ready: true }\n' \
    >"$build/lock-broken/contents/ui/Agenda.qml"

export QT_QPA_PLATFORM=offscreen QML_XHR_ALLOW_FILE_READ=1 QT_FORCE_STDERR_LOGGING=1 QT_NO_XDG_DESKTOP_PORTAL=1

logs="$(mktemp -d)"
trap 'rm -rf "$logs"' EXIT
names=() pids=()
start() { # name command...
    local name="$1"
    shift
    "$@" >"$logs/$name" 2>&1 </dev/null &
    names+=("$name") pids+=("$!")
}

# The checks only read the staged tree, so they run side by side.
start invariants "$root/scripts/check-lockscreen.sh"
start invariants-staged "$root/scripts/check-lockscreen.sh" "$build/io.github.tahmidul612.thyme.lock"
start install "$here/install.sh"
start release "$here/release.sh"
start invariants-selftest "$here/check-lockscreen-selftest.sh"
# Any qmllint warning fails, except the named allowlist in lint.py.
start lint-lockscreen python3 -I "$here/lint.py" "$build/io.github.tahmidul612.thyme.lock/contents/ui"
start lint-plasmoid python3 -I "$here/lint.py" "$build/io.github.tahmidul612.thyme.clock/contents/ui"
start lint-kcm python3 -I "$here/lint.py" "$plasma/kcm/ui"
start kcm "$plasma/kcm/tests/run.sh"
# A private session bus that can't activate services, so no daemon ever answers.
for suite in lockscreen plasmoid; do
    start "suite-$suite" dbus-run-session --config-file="$root/scripts/test-bus.conf" -- \
        "$qt/qmltestrunner" -input "$here/$suite"
done
# The real D-Bus clients against the mock, each on its own private bus. The hang
# and slow-move tests wait out one 25 s D-Bus timeout, beside everything else.
mock=(python3 -I "$plasma/dev/mock_thymed.py" --quiet)
start live-mock "$here/live/run.sh" tst_live.qml "${mock[@]}" --overdue
start live-hang "$here/live/run.sh" tst_hang.qml
start live-slow-move "$here/live/run.sh" tst_slow_move.qml "${mock[@]}" --overdue --move-seconds 31
start live-old-daemon "$here/live/run.sh" tst_live.qml "${mock[@]}" --old-daemon
# And against the real daemon's demo data, when it has been built.
thymed="${THYMED:-$root/target/debug/thymed}"
if [[ -x "$thymed" ]]; then
    start live-demo "$here/live/run.sh" tst_live.qml "$thymed" --demo --no-logind
else
    echo "== live-demo: skipped (build thymed first, or set THYMED)"
fi

status=0
for i in "${!pids[@]}"; do
    if wait "${pids[$i]}"; then result=ok; else result=FAILED status=1; fi
    echo "== ${names[$i]}: $result"
    cat "$logs/${names[$i]}"
done
exit "$status"
