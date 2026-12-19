#!/usr/bin/env bash
# Stage the packages, then run the plasmoid's qmltestrunner suite offscreen.
# usage: plasma/tests/plasmoid/run.sh [qmltestrunner args]
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
"$here/../../stage.sh" >/dev/null
QML_XHR_ALLOW_FILE_READ=1 QT_QPA_PLATFORM=offscreen QT_FORCE_STDERR_LOGGING=1 \
    /usr/lib/qt6/bin/qmltestrunner -input "$here" "$@"
