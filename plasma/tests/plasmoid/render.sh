#!/usr/bin/env bash
# Render every plasmoid view against the fixtures, in walnut and paper.
# usage: plasma/tests/plasmoid/render.sh OUTDIR
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
out="${1:?usage: render.sh OUTDIR}"
mkdir -p "$out"
"$here/../../stage.sh" >/dev/null
pids=()
for face in walnut paper; do
    QML_XHR_ALLOW_FILE_READ=1 QT_FORCE_STDERR_LOGGING=1 QT_QPA_PLATFORM=offscreen \
        /usr/lib/qt6/bin/qml "$here/Render.qml" -- "$face" --out "$out" &
    pids+=("$!")
done
for pid in "${pids[@]}"; do wait "$pid"; done
ls "$out"
