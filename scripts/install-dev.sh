#!/usr/bin/env bash
# Install Thyme's engine for the current user (no root):
#   - builds thymed and thyme in release mode;
#   - copies them to ~/.local/bin;
#   - installs the systemd user unit and the D-Bus activation file;
#   - runs `systemctl --user daemon-reload`.
# It never enables the service unless --enable is given. Safe to re-run.
#
# Usage: scripts/install-dev.sh [--enable] [--no-build] [--bin-dir DIR]
#        scripts/install-dev.sh --uninstall
#   --enable    also enable thymed.service and start it (or restart it if it
#               is already running)
#   --no-build  install binaries already in target/release
#   --bin-dir DIR  install prebuilt binaries from DIR (implies --no-build;
#               used by the release tarball: --bin-dir bin)
#   --uninstall stop and disable the service and remove the files above; your
#               config, cache, learned ranking and keyring entries stay (the end of the output
#               says how to remove those)
#
# Environment: THYME_INSTALL_NO_SYSTEMCTL=1 skips every systemctl call
# (for testing the script under a temporary HOME).
set -euo pipefail

usage() { sed -n '2,/^set /{/^#/s/^# \{0,1\}//p}' "$0"; }

enable=0
uninstall=0
build=1
bin_src=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --enable) enable=1 ;;
    --no-build) build=0 ;;
    --uninstall) uninstall=1 ;;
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

unit="$unitdir/thymed.service"
activation="$dbusdir/io.github.tahmidul612.Thyme.service"

have_systemd() {
  [[ "${THYME_INSTALL_NO_SYSTEMCTL:-0}" != 1 ]] && command -v systemctl >/dev/null \
    && systemctl --user show-environment >/dev/null 2>&1
}

if [[ $uninstall -eq 1 ]]; then
  if have_systemd && [[ -e "$unit" ]]; then
    systemctl --user disable --now thymed.service || echo "note: could not stop thymed.service" >&2
  fi
  for f in "$activation" "$unit" "$bindir/thymed" "$bindir/thyme"; do
    if [[ -e "$f" || -L "$f" ]]; then
      rm -f -- "$f"
      echo "removed $f"
    fi
  done
  if have_systemd; then systemctl --user daemon-reload; fi
  cat <<MSG

Uninstalled. These are yours and were left alone:
  ${XDG_CONFIG_HOME:-$HOME/.config}/thyme    settings and the account list
  ${XDG_CACHE_HOME:-$HOME/.cache}/thyme     cached tasks and events
  ${XDG_STATE_HOME:-$HOME/.local/state}/thyme  what the ranking learned from you
  the "Thyme: <account>" entries in your keyring (\`thyme account remove <id>\`
  deletes one, before uninstalling; or use your keyring manager)
MSG
  exit 0
fi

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
  # Plain text substitution: a path may hold characters sed treats specially.
  while IFS= read -r line; do printf '%s\n' "${line//@BINDIR@/"$bindir"}"; done <"$1" >"$tmp"
  install -Dm644 "$tmp" "$2"
  rm -f "$tmp"
}

echo "==> installing systemd unit to $unitdir"
render "$root/packaging/systemd/thymed.service.in" "$unit"
echo "==> installing D-Bus activation file to $dbusdir"
render "$root/packaging/dbus/io.github.tahmidul612.Thyme.service.in" "$activation"

if [[ "${THYME_INSTALL_NO_SYSTEMCTL:-0}" == 1 ]]; then
  echo "==> skipping systemctl (THYME_INSTALL_NO_SYSTEMCTL=1)"
elif have_systemd; then
  systemctl --user daemon-reload
  if [[ $enable -eq 1 ]]; then
    # Running does not mean enabled: any `thyme` call starts it over D-Bus.
    systemctl --user enable thymed.service
    systemctl --user restart thymed.service
    echo "==> enabled and (re)started thymed.service"
  elif systemctl --user is-active --quiet thymed.service; then
    echo "==> thymed is still running the old version: systemctl --user restart thymed"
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
Uninstall:  scripts/install-dev.sh --uninstall
Try it without accounts:  thymed --demo  (then \`thyme today\` in another terminal)
MSG
