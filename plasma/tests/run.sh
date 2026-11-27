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
cp -r "$build/io.github.OWNER.thyme.lock" "$build/lock-broken"
printf 'import QtQuick\nimport org.thyme.does.not.exist\nItem { property bool ready: true }\n' \
    >"$build/lock-broken/contents/ui/Agenda.qml"

"$root/scripts/check-lockscreen.sh"
"$here/check-lockscreen-selftest.sh" >/dev/null && echo "check-lockscreen self-test: ok"

lint() { # dir files...
    local dir="$1"; shift
    (cd "$dir" && "$qt/qmllint" -I /usr/lib/qt6/qml "$@") 2>&1 | grep -E '^Error' && return 1 || true
}
lint "$build/io.github.OWNER.thyme.lock/contents/ui" ./*.qml lock/*.qml
echo "qmllint lock: no errors"
if [[ -d "$build/io.github.OWNER.thyme.clock/contents/ui" ]]; then
    mapfile -t clock_qml < <(cd "$build/io.github.OWNER.thyme.clock/contents/ui" && find . -name '*.qml' | sort)
    lint "$build/io.github.OWNER.thyme.clock/contents/ui" "${clock_qml[@]}"
    echo "qmllint plasmoid: no errors"
fi

export QT_QPA_PLATFORM=offscreen QML_XHR_ALLOW_FILE_READ=1 QT_FORCE_STDERR_LOGGING=1 QT_NO_XDG_DESKTOP_PORTAL=1
for suite in "$here"/lockscreen "$here"/plasmoid; do
    [[ -d "$suite" ]] || continue
    # A private session bus: no daemon, so nothing outside the test answers.
    dbus-run-session -- "$qt/qmltestrunner" -input "$suite"
done
