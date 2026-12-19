#!/usr/bin/env bash
# Install Thyme's engine for the current user (no root):
#   - builds thymed and thyme in release mode;
#   - copies them to ~/.local/bin;
#   - installs the systemd user unit and the D-Bus activation file;
#   - runs `systemctl --user daemon-reload`.
# It never enables the service unless --enable is given. Safe to re-run.
#
# Usage: scripts/install-dev.sh [--enable] [--no-build] [--bin-dir DIR]
#   --enable    also `systemctl --user enable --now thymed.service`
#               (or restart it if it is already running)
#   --no-build  install binaries already in target/release
#   --bin-dir DIR  install prebuilt binaries from DIR (implies --no-build;
#               used by the release tarball: --bin-dir bin)
#
# Environment: THYME_INSTALL_NO_SYSTEMCTL=1 skips every systemctl call
# (for testing the script under a temporary HOME).
set -euo pipefail

usage() { sed -n '2,17p' "$0" | sed 's/^# \{0,1\}//'; }

enable=0
build=1
bin_src=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --enable) enable=1 ;;
    --no-build) build=0 ;;
    --bin-dir)
      [[ $# -ge 2 ]] || { echo "--bin-dir needs a directory" >&2; exit 2; }
      bin_src="$2"; build=0; shift ;;
    -h | --help) usage; exit 0 ;;
    *) echo "unknown option: $1" >&2; usage >&2; exit 2 ;;
  esac
  shift
done

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
bindir="${XDG_BIN_HOME:-$HOME/.local/bin}"
unitdir="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
dbusdir="${XDG_DATA_HOME:-$HOME/.local/share}/dbus-1/services"

bin_src="${bin_src:-$root/target/release}"

if [[ $build -eq 1 ]]; then
  echo "==> building (release)"
  (cd "$root" && cargo build --release --locked -p thymed -p thyme-cli)
fi

for bin in thymed thyme; do
  if [[ ! -x "$bin_src/$bin" ]]; then
    echo "missing $bin_src/$bin; run without --no-build, or pass --bin-dir" >&2
    exit 1
  fi
done

echo "==> installing binaries to $bindir"
install -Dm755 "$bin_src/thymed" "$bindir/thymed"
install -Dm755 "$bin_src/thyme" "$bindir/thyme"

render() { # template destination
  local tmp
  tmp="$(mktemp)"
  sed "s|@BINDIR@|$bindir|g" "$1" >"$tmp"
  install -Dm644 "$tmp" "$2"
  rm -f "$tmp"
}

echo "==> installing systemd unit to $unitdir"
render "$root/packaging/systemd/thymed.service.in" "$unitdir/thymed.service"
echo "==> installing D-Bus activation file to $dbusdir"
render "$root/packaging/dbus/io.github.tahmidul612.Thyme.service.in" "$dbusdir/io.github.tahmidul612.Thyme.service"

if [[ "${THYME_INSTALL_NO_SYSTEMCTL:-0}" == 1 ]]; then
  echo "==> skipping systemctl (THYME_INSTALL_NO_SYSTEMCTL=1)"
elif command -v systemctl >/dev/null && systemctl --user show-environment >/dev/null 2>&1; then
  systemctl --user daemon-reload
  if [[ $enable -eq 1 ]]; then
    if systemctl --user is-active --quiet thymed.service; then
      systemctl --user restart thymed.service
      echo "==> restarted thymed.service"
    else
      systemctl --user enable --now thymed.service
      echo "==> enabled and started thymed.service"
    fi
  fi
else
  echo "==> no systemd user session; skipping daemon-reload"
fi

case ":$PATH:" in
  *":$bindir:"*) ;;
  *) echo "note: $bindir is not on your PATH" ;;
esac

cat <<MSG

Installed. Next steps:
  thyme account add todoist            # paste your API token (hidden)
  thyme account add ics "Personal"     # paste the calendar's secret ICS address
  systemctl --user enable --now thymed # or re-run this script with --enable
  thyme today
Try it without accounts:  thymed --demo  (then \`thyme today\` in another terminal)
MSG
