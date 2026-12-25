#!/usr/bin/env bash
# Proves scripts/check-lockscreen.sh catches each class of violation: every
# mutation below must make the check fail, and the clean package must pass.
set -uo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
check="$root/scripts/check-lockscreen.sh"
ids="$root/plasma/common/Ids.js"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
status=0

"$check" "$root/plasma/lockscreen" "$ids" >/dev/null 2>&1 || { echo "FAIL: clean package rejected"; status=1; }

mutate() { # name file sed-expression
    rm -rf "$work/pkg"
    cp -r "$root/plasma/lockscreen" "$work/pkg"
    sed -i -E "$3" "$work/pkg/contents/ui/$2"
    if cmp -s "$root/plasma/lockscreen/contents/ui/$2" "$work/pkg/contents/ui/$2"; then
        echo "FAIL: mutation '$1' did not apply"; status=1; return
    fi
    if "$check" "$work/pkg" "$ids" >/dev/null 2>&1; then
        echo "FAIL: '$1' was not caught"; status=1
    else
        echo "ok: $1"
    fi
}

mutate "extra root import"     main.qml           's/^import QtQuick$/import QtQuick\nimport org.kde.kirigami/'
mutate "dbus in root"          main.qml           's/^import QtQuick$/import QtQuick\nimport org.kde.plasma.workspace.dbus as DBus/'
mutate "write call"            Agenda.qml         's/member: "Snapshot"/member: "Complete"/'
mutate "other interface"       Agenda.qml         's/iface: Ids.IFACE_LOCK/iface: Ids.IFACE_CONTROL/'
mutate "settings interface"    Agenda.qml         's/iface: Ids.IFACE_LOCK/iface: "io.github.tahmidul612.Thyme.Settings1"/'
mutate "settings in config"    config.qml         's/^import QtQuick$/import QtQuick\n\/\/ io.github.tahmidul612.Thyme.Settings1/'
mutate "second call"           Agenda.qml         's/^(\s*)function fetch\(\) \{/\1function poke() { DBus.SessionBus.asyncCall({}) }\n\1function fetch() {/'
mutate "console logging"       Agenda.qml         's/^(\s*)function fetch\(\) \{/\1function fetch() { console.warn("x")/'
mutate "Qt.quit"               Agenda.qml         's/^(\s*)function fetch\(\) \{/\1function fetch() { Qt.quit()/'
mutate "MouseArea"             lock/LockView.qml  's/^(\s*)property real dx: 0/\1MouseArea { anchors.fill: parent }\n\1property real dx: 0/'
mutate "focus"                 lock/LockView.qml  's/^(\s*)property real dx: 0/\1focus: true\n\1property real dx: 0/'
mutate "Keys"                  lock/LockView.qml  's/^(\s*)property real dx: 0/\1Keys.onPressed: {}\n\1property real dx: 0/'
mutate "rich text"             lock/PlainText.qml 's/Text\.PlainText/Text.RichText/'
mutate "bare Text"             lock/QuietView.qml 's/^(\s*)PlainText \{/\1Text {/'
mutate "XHR file read"         Agenda.qml         's/^(\s*)function fetch\(\) \{/\1function fetch() { new XMLHttpRequest()/'
mutate "Loader of other file"  lock/LockView.qml  's/^(\s*)property real dx: 0/\1Loader { source: "\/tmp\/x.qml" }\n\1property real dx: 0/'
mutate "network url"           lock/Theme.qml     's#"\.\./\.\./fonts/BricolageGrotesque\.ttf"#"https://example.invalid/f.ttf"#'
mutate "dbus Properties"       Agenda.qml         's/^(\s*)DBus\.SignalWatcher \{/\1DBus.Properties { }\n\1DBus.SignalWatcher {/'
mutate "new Window"            lock/LockView.qml  's/^(\s*)property real dx: 0/\1Window { visible: true }\n\1property real dx: 0/'
mutate "dynamic Qt member"     Agenda.qml         's/^(\s*)function fetch\(\) \{/\1function fetch() { Qt["qu" + "it"]()/'
mutate "numeric textFormat"    lock/QuietView.qml 's/^(\s*)PlainText \{/\1PlainText { textFormat: 2/'
mutate "unpinned PlainText"    lock/PlainText.qml '/onTextFormatChanged/d'
mutate "Popup"                 lock/LockView.qml  's/^(\s*)property real dx: 0/\1Popup { }\n\1property real dx: 0/'
mutate "print()"               Agenda.qml         's/^(\s*)function fetch\(\) \{/\1function fetch() { print("x")/'
mutate "aliased Qt"            Agenda.qml         's/^(\s*)function fetch\(\) \{/\1function fetch() { const q = Qt; q.beep()/'
mutate "aliased console"       Agenda.qml         's/^(\s*)function fetch\(\) \{/\1function fetch() { const c = [console]/'
mutate "eval"                  Agenda.qml         's/^(\s*)function fetch\(\) \{/\1function fetch() { eval("1")/'
mutate "code after ' //'"      Agenda.qml         "s/^(\s*)function fetch\(\) \{/\1function fetch() { const s = 'a \/\/'; Qt.quit()/"
mutate "accessible action"     lock/LockView.qml  's/^(\s*)property real dx: 0/\1Accessible.onPressAction: {}\n\1property real dx: 0/'
mutate "BorderImage"           lock/LockView.qml  's/^(\s*)property real dx: 0/\1BorderImage { }\n\1property real dx: 0/'
mutate "preview in QML"        lock/LockView.qml  's/^(\s*)property real dx: 0/\1property url p: "..\/..\/images\/x"\n\1property real dx: 0/'
mutate "SystemBus"             Agenda.qml         's/DBus\.SessionBus\.asyncCall/DBus.SystemBus.asyncCall/'

rm -rf "$work/pkg"; cp -r "$root/plasma/lockscreen" "$work/pkg"; : > "$work/pkg/contents/ui/libplugin.so"
if "$check" "$work/pkg" "$ids" >/dev/null 2>&1; then echo "FAIL: compiled plugin not caught"; status=1; else echo "ok: compiled plugin"; fi

# The same, hidden in the identifiers.
for line in 'var IFACE_SETTINGS = "x"' 'IFACE_LOCK = "io.github.tahmidul612.Thyme." + "Agenda1"'; do
    cp "$ids" "$work/Ids.js"
    echo "$line" >>"$work/Ids.js"
    if "$check" "$root/plasma/lockscreen" "$work/Ids.js" >/dev/null 2>&1; then
        echo "FAIL: not caught in Ids.js: $line"; status=1
    else
        echo "ok: Ids.js: $line"
    fi
done

images="$work/pkg/contents/images"
rm -rf "$work/pkg"; cp -r "$root/plasma/lockscreen" "$work/pkg"; mkdir -p "$images"
printf '\x89PNG\r\n\x1a\n' >"$images/lock-thumbnail-400x250.png"
"$check" "$work/pkg" "$ids" >/dev/null 2>&1 || { echo "FAIL: preview picture rejected"; status=1; }
cp "$images/lock-thumbnail-400x250.png" "$images/other.png"
if "$check" "$work/pkg" "$ids" >/dev/null 2>&1; then echo "FAIL: unlisted picture not caught"; status=1; else echo "ok: unlisted picture"; fi
rm "$images/other.png"; echo '<svg/>' >"$images/lock-thumbnail-400x250.png"
if "$check" "$work/pkg" "$ids" >/dev/null 2>&1; then echo "FAIL: fake PNG not caught"; status=1; else echo "ok: fake PNG"; fi

exit $status
