#!/usr/bin/env bash
# Greeter smoke test: runs the real lock-screen greeter in testing mode with
# the staged Thyme wallpaper and the mock daemon. It NEVER locks the session:
# `kscreenlocker_greet --testing` draws the lock UI and `timeout` ends it.
# The greeter covers the screens until then (default 25 s).
#
#   plasma/dev/greeter-smoke.sh [SECONDS] [-- MOCK_ARGS…]
#   plasma/dev/greeter-smoke.sh 30 -- --cycle 6 --swap 60 --drift 30
#
# THYMED=/path/to/thymed serves `thymed --demo` instead of the mock.
# PRIMARY=DP-2 sets the wallpaper's PrimaryOutput config key for the run.
# SHOTS="5 13 21" takes screenshots then (KWin may blank the lock surface).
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
lock=io.github.tahmidul612.thyme.lock

"$plasma/stage.sh" "$out/build" >/dev/null
mkdir -p "$out/data/plasma/wallpapers" "$out/config"
cp -r "$out/build/$lock" "$out/data/plasma/wallpapers/$lock"
# Probe: the committed package never logs (console.* is banned), so this run's
# staged copy gets a 2 s timer reporting each screen's state to the journal.
# KWin blanks lock surfaces in screenshots, and grabToImage never completes in
# the greeter, so this log is the evidence; see plasma/dev/render-lock.qml for pixels.
python3 -I - "$out/data/plasma/wallpapers/$lock/contents/ui/Agenda.qml" <<'PY'
import sys
p = sys.argv[1]
s = open(p).read()
probe = """
    Timer {
        interval: 2000; running: true; repeat: true
        onTriggered: console.warn("THYME-SMOKE screen=" + agenda.screenName + "@" + agenda.winX + " primary=" + agenda.isPrimary
            + " ready=" + agenda.ready + " state=" + (agenda.snapshot ? agenda.snapshot.state : "-")
            + " view=" + agenda.view + " prompt=" + (agenda.promptHolder !== null))
    }
"""
i = s.rindex("Component.onCompleted")
open(p, "w").write(s[:i] + probe.lstrip("\n") + "\n    " + s[i:])
PY
cat >"$out/config/kscreenlockerrc" <<EOF
[Greeter]
WallpaperPlugin=$lock

[Greeter][LnF][General]
alwaysShowClock=false

[Greeter][Wallpaper][$lock][General]
PrimaryOutput=${PRIMARY:-}
EOF

# A private session bus, so a real thymed (if running) is never touched.
# Screenshots go through KWin on the real session bus, so pass its address in.
THYMED="${THYMED:-}" SHOTS="${SHOTS:-}" dbus-run-session 2>"$out/bus.log" -- bash -s "$out" "$secs" "$here" "${DBUS_SESSION_BUS_ADDRESS:-}" "${mock_args[@]}" <<'INNER'
out="$1"; secs="$2"; here="$3"; real_bus="$4"; shift 4
if [[ -n "${THYMED:-}" ]]; then
    # The real daemon's demo mode; its home dirs stay inside $out.
    XDG_CONFIG_HOME="$out/config" XDG_DATA_HOME="$out/thymed-data" XDG_STATE_HOME="$out/thymed-state" \
        XDG_CACHE_HOME="$out/thymed-cache" "$THYMED" --demo 2>"$out/mock.log" &
else
    python3 -I "$here/mock_thymed.py" "$@" 2>"$out/mock.log" &
fi
mock=$!
sleep 1
since="$(date '+%Y-%m-%d %H:%M:%S')"
QT_FORCE_STDERR_LOGGING=1 XDG_CONFIG_HOME="$out/config" XDG_DATA_HOME="$out/data" XDG_DATA_DIRS="$out/data:/usr/local/share:/usr/share" \
    timeout "$secs" /usr/lib/kscreenlocker_greet --testing >"$out/greeter.stdout" 2>"$out/greeter.stderr" &
greeter=$!
# Screenshots part-way through (best effort).
# shellcheck disable=SC2086 # SHOTS is a list of seconds
for t in ${SHOTS:-}; do
    ( sleep "$t"; DBUS_SESSION_BUS_ADDRESS="$real_bus" timeout 8 spectacle -b -n -f -o "$out/shot-${t}s.png" >/dev/null 2>&1 ) &
done
wait "$greeter"
echo "$?" >"$out/greeter.exit"
kill "$mock" 2>/dev/null
wait "$mock" 2>/dev/null
# The greeter D-Bus-activates helpers (portals, ksecretd) on this private bus;
# end everything that carries its address so nothing outlives the run.
for env in /proc/[0-9]*/environ; do
    pid="${env#/proc/}"; pid="${pid%/environ}"
    [[ "$pid" == "$$" ]] && continue
    if { tr '\0' '\n' <"$env"; } 2>/dev/null | grep -qxF "DBUS_SESSION_BUS_ADDRESS=$DBUS_SESSION_BUS_ADDRESS"; then
        kill "$pid" 2>/dev/null
    fi
done
sleep 1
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
echo "seen (screen, state, view):"
grep -hoE 'THYME-SMOKE .*' "$out/journal.log" "$out/greeter.stderr" | sed -E 's/^THYME-SMOKE //' | sort | uniq -c | sed 's/^/  /'
ours="$(grep -hE "plasma/wallpapers/$lock" "$out/journal.log" "$out/greeter.stderr" | grep -v THYME-SMOKE || true)"

fail=0
[[ "$code" == 124 ]] || { echo "FAIL: greeter exited $code before the timeout"; fail=1; }
[[ -z "$stdout_extra" ]] || { echo "FAIL: unexpected greeter stdout: $stdout_extra"; fail=1; }
if [[ -z "${THYMED:-}" ]]; then # the mock logs every call; thymed doesn't
    [[ "$snapshots" -ge 1 ]] || { echo "FAIL: the wallpaper never pulled a Snapshot"; fail=1; }
    [[ "$others" -eq 0 ]] || { echo "FAIL: the greeter called something other than Snapshot"; fail=1; }
fi
grep -qh 'THYME-SMOKE.*ready=true' "$out/journal.log" "$out/greeter.stderr" || { echo "FAIL: the agenda never went live"; fail=1; }
[[ -z "$ours" ]] || { echo "FAIL: QML warnings from the lock package:"; echo "$ours"; fail=1; }
[[ "$fail" -eq 0 ]] && echo "greeter smoke: ok"
exit "$fail"
