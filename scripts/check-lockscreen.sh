#!/usr/bin/env bash
# Lock-screen invariant check (docs/plan.md § 2, AGENTS.md § Security Invariants).
#
# The greeter runs our QML in-process and unlocks on exit code 0 or a stdout
# line "Unlocked", so the lock package must stay pure, read-only QML:
#   - the root main.qml imports only QtQuick and org.kde.plasma.plasmoid;
#   - every greeter file imports only from an allowlist;
#   - the only D-Bus call is LockView1.Snapshot, made from Agenda.qml;
#   - nothing in the package names Settings1, the interface that writes;
#   - no input, focus, console output, quitting, processes, file or network reads;
#   - all text is Text.PlainText, through PlainText.qml;
#   - no compiled plugins;
#   - pictures are two named previews, which no greeter file may refer to.
# config.qml runs in System Settings, not the greeter, and is exempt by name.
#
# usage: scripts/check-lockscreen.sh [PACKAGE_DIR] [IDS_JS]
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
pkg="${1:-$root/plasma/lockscreen}"
ids="${2:-$root/plasma/common/Ids.js}"
ui="$pkg/contents/ui"
fail=0

err() { printf 'check-lockscreen: %s\n' "$*" >&2; fail=1; }

[[ -f "$ui/main.qml" ]] || { err "missing $ui/main.qml"; exit 1; }

# Greeter files: every .qml/.js under contents/ui except config.qml.
mapfile -t files < <(find "$ui" -type f \( -name '*.qml' -o -name '*.js' \) ! -path "$ui/config.qml" | sort)

# Strip // comments so prose can't trip a rule. A trailing comment is stripped
# only when no quote precedes it, so code after a string holding ` //` stays visible.
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
strip() { sed -E -e 's#^[[:space:]]*//.*$##' -e "s#^([^\"'\`]*)[[:space:]]//.*\$#\1#" "$1"; }
for f in "${files[@]}"; do
    rel="${f#"$ui"/}"
    mkdir -p "$tmp/$(dirname "$rel")"
    strip "$f" >"$tmp/$rel"
done

# 1. Root imports: exactly QtQuick and org.kde.plasma.plasmoid.
root_imports="$(grep -E '^[[:space:]]*import[[:space:]]' "$tmp/main.qml" | sed -E 's/[[:space:]]+/ /g; s/^ //; s/ $//' | LC_ALL=C sort -u)"
expected="$(printf 'import QtQuick\nimport org.kde.plasma.plasmoid\n' | LC_ALL=C sort -u)"
[[ "$root_imports" == "$expected" ]] || err "main.qml imports must be exactly QtQuick and org.kde.plasma.plasmoid, got: $(echo "$root_imports" | tr '\n' ';')"
grep -qE 'source:[[:space:]]*"Agenda\.qml"' "$tmp/main.qml" || err "main.qml must load Agenda.qml through its Loader"

# 2. Import allowlist for every greeter file.
allowed='^import (QtQuick|QtQuick\.Window|QtQuick\.Shapes|org\.kde\.plasma\.plasmoid|org\.kde\.plasma\.workspace\.dbus as DBus|"Ids\.js" as Ids|"lock")$'
for f in "${files[@]}"; do
    rel="${f#"$ui"/}"
    while IFS= read -r line; do
        norm="$(echo "$line" | sed -E 's/[[:space:]]+/ /g; s/^ //; s/ $//')"
        [[ "$norm" =~ $allowed ]] || err "$rel: import not allowed: $norm"
        if [[ "$norm" == *workspace.dbus* && "$rel" != "Agenda.qml" ]]; then
            err "$rel: only Agenda.qml may import the D-Bus module"
        fi
        if [[ "$norm" == *plasma.plasmoid* && "$rel" != "main.qml" ]]; then
            err "$rel: only main.qml may import org.kde.plasma.plasmoid"
        fi
    done < <(grep -E '^[[:space:]]*import[[:space:]]' "$tmp/$rel" || true)
done

# 3. D-Bus: one asyncCall, to LockView1.Snapshot, from Agenda.qml.
calls="$(grep -rEo 'asyncCall' "$tmp" | wc -l)"
[[ "$calls" -le 1 ]] || err "expected at most one asyncCall, found $calls"
if grep -rlE 'asyncCall' "$tmp" | grep -vq '/Agenda\.qml$'; then
    err "asyncCall outside Agenda.qml"
fi
members="$(grep -rhoE 'member:[[:space:]]*[^,}]+' "$tmp" | sed -E 's/member:[[:space:]]*//; s/[[:space:]]+$//' | LC_ALL=C sort -u)"
[[ -z "$members" || "$members" == '"Snapshot"' ]] || err "D-Bus member allowlist is Snapshot only, got: $(echo "$members" | tr '\n' ' ')"
ifaces="$(grep -rhoE 'iface:[[:space:]]*[^,}]+' "$tmp" | sed -E 's/iface:[[:space:]]*//; s/[[:space:]]+$//' | LC_ALL=C sort -u)"
[[ -z "$ifaces" || "$ifaces" == 'Ids.IFACE_LOCK' ]] || err "D-Bus iface must be Ids.IFACE_LOCK, got: $(echo "$ifaces" | tr '\n' ' ')"
grep -qE 'IFACE_LOCK = "io\.github\.[A-Za-z0-9_-]+\.Thyme\.LockView1"' "$ids" || err "$ids: IFACE_LOCK must be …Thyme.LockView1"
if grep -qE '^[[:space:]]*import' "$ids"; then err "$ids: must import nothing"; fi

# The settings interface is not even named here: not in a comment, not in
# config.qml, and not in the identifiers the package shares with the plasmoid.
while IFS= read -r hit; do
    err "the lock package must not name the settings interface: ${hit#"$pkg"/}"
done < <(grep -rniE 'settings1|iface_settings|thyme\.error' "$pkg" "$ids" --include='*.qml' --include='*.js' --include='*.json' --include='*.xml' --include=qmldir || true)
[[ "$(grep -cE 'IFACE_LOCK' "$ids")" == 1 ]] || err "$ids: IFACE_LOCK must be set once"

# 4. Banned constructs.
banned=(
    '\bconsole\b' '\bprint[[:space:]]*\(' '\bquit\b' '\beval\b' '\bFunction\b' '\bWorkerScript\b' '\bLoggingCategory\b'
    'Accessible\.on[A-Z]' '`' '\bQt([^.A-Za-z0-9_]|$)' 'Qt\.quit' 'Qt\.exit' 'Qt\.openUrlExternally' 'Qt\.createQmlObject' 'Qt\.createComponent' 'Qt\.include'
    '\bMouseArea\b' '\bTapHandler\b' '\bDragHandler\b' '\bHoverHandler\b' '\bPointHandler\b' '\bWheelHandler\b'
    '\bPinchHandler\b' '\bFlickable\b' '\bKeys\.' '\bShortcut\b' '\bfocus[[:space:]]*:' 'forceActiveFocus'
    'activeFocusOnTab' '\bFocusScope\b'
    '\bProcess\b' 'executable' '\bXmlListModel\b' 'XMLHttpRequest' '\bFileDialog\b' '\bFolderListModel\b'
    '\bTextInput\b' '\bTextEdit\b' '\bTextField\b' '\bTextArea\b' 'Text\.RichText' 'Text\.StyledText'
    'Text\.MarkdownText' 'Text\.AutoText' 'onLinkActivated' '\bImage\b' '\bAnimatedImage\b' '\bWebEngine' '\bWebView\b'
    'file:' 'https?:' '\bSystemBus\b' 'DBus\.Properties' '\bProperties[[:space:]]*\{' 'registerObject' 'registerService'
    '\bBorderImage\b' '\bSpriteSequence\b' '\bAnimatedSprite\b' '\bimages/' '\.(png|jpe?g|svgz?|webp|gif|bmp)\b'
    '\bWindow[[:space:]]*\{' '\bApplicationWindow\b' '\bPopup\b' '\bDialog\b' '\bDrawer\b' '\bMenu\b'
    'Qt[[:space:]]*\[' 'grabToImage' 'saveToFile' 'Bus\.call\(' 'Bus\.[A-Za-z]*[Ss]ync\(' 'Qt\.application\.(quit|exit)'
)
for pat in "${banned[@]}"; do
    while IFS= read -r hit; do
        err "banned construct /$pat/: ${hit#"$tmp"/}"
    done < <(grep -rnE "$pat" "$tmp" || true)
done

# Loaders may only load Agenda.qml (from main.qml).
while IFS= read -r hit; do
    err "Loader/source outside main.qml's Agenda.qml: ${hit#"$tmp"/}"
done < <(grep -rnE '\bsource(Component)?[[:space:]]*:' "$tmp" | grep -vE '^'"$tmp"'/main\.qml:[0-9]+:[[:space:]]*source:[[:space:]]*"Agenda\.qml"' | grep -vE '^'"$tmp"'/lock/Theme\.qml:[0-9]+:[[:space:]]*source:[[:space:]]*Qt\.resolvedUrl\("\.\./\.\./fonts/BricolageGrotesque\.ttf"\)' || true)
fl="$(grep -rlE '\bFontLoader\b' "$tmp" | sed "s#^$tmp/##" | sort -u | tr '\n' ' ')"
[[ -z "$fl" || "$fl" == "lock/Theme.qml " ]] || err "FontLoader allowed only in lock/Theme.qml (bundled font), found in: $fl"

# 5. Text is PlainText: bare Text only in PlainText.qml and main.qml, both pinned to PlainText.
while IFS= read -r hit; do
    err "bare Text element (use PlainText): ${hit#"$tmp"/}"
done < <(grep -rnE '(^|[^A-Za-z.])Text[[:space:]]*\{' "$tmp" | grep -vE "^$tmp/(main\.qml|lock/PlainText\.qml):" || true)
# textFormat may appear only as the PlainText pin, and only in those two files
# (numeric values such as `textFormat: 2` would otherwise slip past).
while IFS= read -r hit; do
    err "textFormat outside the PlainText pin: ${hit#"$tmp"/}"
done < <(grep -rnE 'textFormat' "$tmp" | grep -vE "^$tmp/(main\.qml|lock/PlainText\.qml):[0-9]+:[[:space:]]*(textFormat:[[:space:]]*Text\.PlainText|onTextFormatChanged:[[:space:]]*if \(textFormat !== Text\.PlainText\) textFormat = Text\.PlainText)[[:space:]]*$" || true)
grep -qE 'onTextFormatChanged' "$tmp/lock/PlainText.qml" 2>/dev/null || err "lock/PlainText.qml must re-assert Text.PlainText in onTextFormatChanged"
for f in main.qml lock/PlainText.qml; do
    [[ -f "$tmp/$f" ]] || { err "missing $f"; continue; }
    grep -qE 'textFormat:[[:space:]]*Text\.PlainText' "$tmp/$f" || err "$f: Text must set textFormat: Text.PlainText"
done

# 6. No compiled code: only QML, JS, data and the bundled font in the package.
while IFS= read -r f; do
    err "file type not allowed in the lock package: ${f#"$pkg"/}"
done < <(find "$pkg" -type f ! \( -name '*.qml' -o -name '*.js' -o -name '*.json' -o -name '*.xml' -o -name qmldir -o -name '*.ttf' -o -name 'OFL.txt' -o -name '*.md' \
    -o -path "$pkg/contents/images/lock-preview-1920x1080.png" -o -path "$pkg/contents/images/lock-thumbnail-400x250.png" \))
# The staged package adds two passive preview pictures; they must be real PNG files.
while IFS= read -r f; do
    [[ "$(head -c 8 "$f" | od -An -tx1 | tr -d ' \n')" == 89504e470d0a1a0a ]] || err "not a PNG: ${f#"$pkg"/}"
done < <(find "$pkg" -name '*.png')
while IFS= read -r q; do
    if grep -qE '^[[:space:]]*(plugin|optional plugin|classname|linktarget)\b' "$q"; then
        err "${q#"$pkg"/}: qmldir must not declare a plugin"
    fi
done < <(find "$pkg" -name qmldir)

if [[ "$fail" -ne 0 ]]; then
    echo "check-lockscreen: FAILED" >&2
    exit 1
fi
echo "check-lockscreen: ok (${#files[@]} greeter files)"
