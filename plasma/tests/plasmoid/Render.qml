import QtQuick
import QtQuick.Window

import "../../build/io.github.tahmidul612.thyme.clock/contents/ui"
import "FixtureTokens.js" as F

// Renders every plasmoid view against the fixtures to PNG files, then quits.
// usage: plasma/tests/plasmoid/render.sh OUTDIR
Window {
    id: win

    property string face: Qt.application.arguments.indexOf("paper") >= 0 ? "paper" : "walnut"
    property string out: {
        const a = Qt.application.arguments
        const i = a.indexOf("--out")
        return i >= 0 ? a[i + 1] : "/tmp"
    }
    readonly property url fix: Qt.resolvedUrl("../../dev/fixtures/")
    readonly property var day: F.load(fix + "today.json")
    readonly property var ahead: F.load(fix + "ahead.json")
    readonly property var tk: F.tokens(face === "paper" ? Theme.paper : Theme.walnut, bricolage.name)
    readonly property date now: new Date(2026, 10, 27, 13, 42)

    function i18n(s, ...a) { return F.fill(s, a) }
    function i18nc(c, s, ...a) { return F.fill(s, a) }
    function i18np(s, p, n, ...a) { return F.fill(n === 1 ? s : p, [n].concat(a)) }

    width: 1700
    height: 1100
    visible: true
    color: "#4a2e1e"

    FontLoader {
        id: bricolage
        source: "../../build/io.github.tahmidul612.thyme.clock/contents/fonts/BricolageGrotesque.ttf"
    }

    Rectangle {
        id: panel
        width: 760
        height: 34
        color: "#2d211b"
        CompactHorizontal {
            id: hcompact
            anchors.centerIn: parent
            width: implicitWidth
            height: 28
            tokens: win.tk
            day: win.day
            now: win.now
            panelFg: "#f0e9de"
            panelFg2: "#c0b5a6"
        }
    }
    Rectangle {
        id: panelTask
        y: 40
        width: 760
        height: 34
        color: "#2d211b"
        CompactHorizontal {
            id: hcompactTask
            anchors.centerIn: parent
            width: implicitWidth
            height: 28
            tokens: win.tk
            day: win.day
            now: win.now
            phase: 1
            panelFg: "#f0e9de"
            panelFg2: "#c0b5a6"
        }
    }
    Rectangle {
        id: vpanel
        x: 0
        y: 90
        width: 56
        height: 420
        color: "#2d211b"
        CompactVertical {
            anchors.fill: parent
            tokens: win.tk
            day: win.day
            now: win.now
            panelFg: "#f0e9de"
            railTrack: "#29f0e9de"
        }
    }
    Rectangle {
        id: tipBox
        x: 80
        y: 90
        width: Math.max(280, tip.implicitWidth)
        height: tip.implicitHeight
        radius: 10
        color: win.tk.surface
        border.width: 1.5
        border.color: win.tk.ink
        ToolTipView {
            id: tip
            tokens: win.tk
            day: win.day
            now: win.now
        }
    }
    PopupView {
        id: popup
        x: 80
        y: 220
        width: 780
        height: implicitHeight
        tokens: win.tk
        day: win.day
        now: win.now
    }
    Item {
        id: deskBox
        x: 900
        y: 90
        width: 540
        height: desk.implicitHeight + 70
        DesktopView {
            id: desk
            x: 20
            y: 20
            width: 500
            tokens: win.tk
            day: win.day
            ahead: win.ahead
            now: win.now
        }
    }
    PopupView {
        id: idle
        x: 900
        y: 820
        width: 600
        height: 260
        tokens: win.tk
        running: false
    }

    function shoot(item, name, next) {
        item.grabToImage(r => {
            r.saveToFile(out + "/" + face + "-" + name + ".png")
            next()
        })
    }

    Timer {
        interval: 600
        running: true
        onTriggered: {
            win.shoot(panel, "compact-h-event", () =>
                win.shoot(panelTask, "compact-h-task", () =>
                    win.shoot(vpanel, "compact-v", () =>
                        win.shoot(tipBox, "tooltip", () =>
                            win.shoot(popup, "popup", () =>
                                win.shoot(deskBox, "desktop", () =>
                                    win.shoot(idle, "not-running", () => Qt.quit())))))))
        }
    }
}
