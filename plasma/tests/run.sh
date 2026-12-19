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

"$root/scripts/check-lockscreen.sh"
"$here/check-lockscreen-selftest.sh" >/dev/null && echo "check-lockscreen self-test: ok"

# Any qmllint warning fails, except the named allowlist in lint.py.
python3 -I "$here/lint.py" "$build/io.github.tahmidul612.thyme.lock/contents/ui"
if [[ -d "$build/io.github.tahmidul612.thyme.clock/contents/ui" ]]; then
    python3 -I "$here/lint.py" "$build/io.github.tahmidul612.thyme.clock/contents/ui"
fi

export QT_QPA_PLATFORM=offscreen QML_XHR_ALLOW_FILE_READ=1 QT_FORCE_STDERR_LOGGING=1 QT_NO_XDG_DESKTOP_PORTAL=1
for suite in "$here"/lockscreen "$here"/plasmoid; do
    [[ -d "$suite" ]] || continue
    # A private session bus: no daemon, so nothing outside the test answers.
    dbus-run-session -- "$qt/qmltestrunner" -input "$suite"
done
