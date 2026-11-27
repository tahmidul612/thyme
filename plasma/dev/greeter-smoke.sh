#!/usr/bin/env bash
# Greeter smoke test: runs the real lock-screen greeter in testing mode with
# the staged Thyme wallpaper and the mock daemon. It NEVER locks the session:
# `kscreenlocker_greet --testing` draws the lock UI and `timeout` ends it.
# The greeter covers the screens until then (default 25 s).
#
#   plasma/dev/greeter-smoke.sh [SECONDS] [-- MOCK_ARGS…]
#   plasma/dev/greeter-smoke.sh 30 -- --cycle 6 --swap 60 --drift 30
#
# Results go to $OUT (default: a new temp dir): greeter stdout/stderr, exit
# code, the mock's call log, screenshots, and the journal's QML warnings.
# Pass/fail: the greeter must still be running at the timeout (exit 124),
# print nothing but its own "Locked at" line, and pull Snapshot at least once.
set -uo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
plasma="$(dirname "$here")"
secs="${1:-25}"
shift || true
[[ "${1:-}" == "--" ]] && shift
mock_args=("$@")
out="${OUT:-$(mktemp -d -t thyme-greeter.XXXXXX)}"
lock=io.github.OWNER.thyme.lock

"$plasma/stage.sh" "$out/build" >/dev/null
mkdir -p "$out/data/plasma/wallpapers" "$out/config"
cp -r "$out/build/$lock" "$out/data/plasma/wallpapers/$lock"
cat >"$out/config/kscreenlockerrc" <<EOF
[Greeter]
WallpaperPlugin=$lock

[Greeter][LnF][General]
alwaysShowClock=false
EOF

# A private session bus, so a real thymed (if running) is never touched.
dbus-run-session -- bash -s "$out" "$secs" "$here" "${mock_args[@]}" <<'INNER'
out="$1"; secs="$2"; here="$3"; shift 3
python3 -I "$here/mock_thymed.py" "$@" 2>"$out/mock.log" &
mock=$!
sleep 1
since="$(date '+%Y-%m-%d %H:%M:%S')"
XDG_CONFIG_HOME="$out/config" XDG_DATA_DIRS="$out/data:/usr/local/share:/usr/share" \
    timeout "$secs" /usr/lib/kscreenlocker_greet --testing >"$out/greeter.stdout" 2>"$out/greeter.stderr" &
greeter=$!
# Screenshots part-way through (best effort).
for t in 6 $((secs / 2)) $((secs - 4)); do
    ( sleep "$t"; spectacle -b -n -f -o "$out/shot-${t}s.png" >/dev/null 2>&1 ) &
done
wait "$greeter"
echo "$?" >"$out/greeter.exit"
kill "$mock" 2>/dev/null
wait 2>/dev/null
journalctl --user --since "$since" -o cat 2>/dev/null | grep -iE 'thyme|wallpaper|qml' >"$out/journal.log" || true
INNER

code="$(cat "$out/greeter.exit")"
snapshots="$(grep -c 'call Snapshot' "$out/mock.log" || true)"
others="$(grep 'call ' "$out/mock.log" | grep -vc 'call Snapshot' || true)"
stdout_extra="$(grep -v '^Locked at' "$out/greeter.stdout" || true)"

echo "out:        $out"
echo "exit:       $code (124 = still running at the timeout)"
echo "snapshots:  $snapshots Snapshot calls; other calls: $others"
echo "stdout:     $(tr '\n' ' ' <"$out/greeter.stdout")"
find "$out" -maxdepth 1 -name 'shot-*.png' | sort | sed 's/^/shot:       /'

fail=0
[[ "$code" == 124 ]] || { echo "FAIL: greeter exited $code before the timeout"; fail=1; }
[[ -z "$stdout_extra" ]] || { echo "FAIL: unexpected greeter stdout: $stdout_extra"; fail=1; }
[[ "$snapshots" -ge 1 ]] || { echo "FAIL: the wallpaper never pulled a Snapshot"; fail=1; }
[[ "$others" -eq 0 ]] || { echo "FAIL: the greeter called something other than Snapshot"; fail=1; }
[[ "$fail" -eq 0 ]] && echo "greeter smoke: ok"
exit "$fail"
