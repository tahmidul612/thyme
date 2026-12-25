#!/usr/bin/env bash
# Resource numbers for the budget table (docs/plan.md § 5), on a private bus
# with invented data and a temporary HOME. Never touches a running thymed.
#
# usage: scripts/bench/resources.sh [BUSY_S] [IDLE_S] [EVENTS] [TASKS] [SYNC_GAP_S]
#   defaults: 30 25 2000 500 1 (about a minute in all)
#   BENCH_BIN=path  a prebuilt bench_daemon (default: builds the example)
set -euo pipefail
busy="${1:-30}" idle="${2:-25}" events="${3:-2000}" tasks="${4:-500}" gap="${5:-1}"
root="$(cd "$(dirname "$0")/../.." && pwd)"
if [[ -z "${BENCH_BIN:-}" ]]; then
  (cd "$root" && cargo build --release --locked -q -p thymed --example bench_daemon)
  BENCH_BIN="$root/target/release/examples/bench_daemon"
fi
tmp="$(mktemp -d)"
pids=()
cleanup() { for p in "${pids[@]}"; do kill "$p" 2>/dev/null || true; done; rm -rf "$tmp"; }
trap cleanup EXIT

exec 8< <(exec dbus-daemon --config-file="$root/scripts/test-bus.conf" --nofork --print-address=1 --print-pid=1)
read -r -u8 addr; read -r -u8 p; pids+=("$p")
exec 7< <(exec python3 "$root/scripts/bench/fixture_server.py" "$events" "$tasks")
pids+=("$!"); read -r -u7 port
export DBUS_SESSION_BUS_ADDRESS="$addr" HOME="$tmp" XDG_CONFIG_HOME="$tmp/c" XDG_CACHE_HOME="$tmp/k" XDG_DATA_HOME="$tmp/d"
THYME_LOG=warn "$BENCH_BIN" "http://127.0.0.1:$port" "$tmp/k/cache.sqlite" &
d=$!; pids+=("$d")

name=io.github.tahmidul612.Thyme obj=/io/github/tahmidul612/Thyme
call() { busctl --user --address="$addr" call "$name" "$obj" "$name.$1" "$2" "${@:3}"; }
for _ in $(seq 100); do call Control1 Status 2>/dev/null | grep -q 'state.*ok' && break; sleep .1; done
status() { awk -v k="$1:" '$1==k{print $2}' "/proc/$d/status"; }
fds() { find "/proc/$d/fd" -mindepth 1 | wc -l; }
cpu() { awk '{print $14+$15}' "/proc/$d/stat"; }          # ticks (10 ms)
wrote() { awk '/^write_bytes/{print $2}' "/proc/$d/io"; }
ms() { local s=$EPOCHREALTIME; "$@" >/dev/null; local e=$EPOCHREALTIME; echo $(((${e/./} - ${s/./}) / 1000)); }
row() { printf '%-9s rss_kb=%s hwm_kb=%s fds=%s threads=%s cpu_ticks=%s switches=%s written=%s\n' \
  "$1" "$(status VmRSS)" "$(status VmHWM)" "$(fds)" "$(status Threads)" "$(cpu)" "$(status voluntary_ctxt_switches)" "$(wrote)"; }

row start
echo "latency_ms today=$(ms call Agenda1 Today) ahead=$(ms call Agenda1 Ahead u 7) snapshot=$(ms call LockView1 Snapshot) (busctl spawn: $(ms busctl --version))"
echo "snapshot_bytes=$(call LockView1 Snapshot | python3 -c 'import sys,json,shlex;print(len(shlex.split(sys.stdin.read())[1].encode()))')"
end=$((SECONDS + busy)); n=0; next=$((SECONDS + busy / 6))
while ((SECONDS < end)); do
  call Agenda1 Refresh; n=$((n + 1)); sleep "$gap"
  call Agenda1 Today >/dev/null; call LockView1 Snapshot >/dev/null
  if ((SECONDS >= next)); then row "sync#$n"; next=$((SECONDS + busy / 6)); fi
done
sleep 1; row idle-0; sleep "$idle"; row "idle-${idle}s"
