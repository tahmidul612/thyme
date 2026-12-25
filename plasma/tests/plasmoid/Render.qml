import QtQuick
import QtQuick.Window

import "../../build/io.github.tahmidul612.thyme.clock/contents/ui"
import "../../dev/Scenarios.js" as Sc
import "FixtureTokens.js" as F

// Renders every plasmoid view and state from the fixtures to PNG files.
// usage: plasma/tests/plasmoid/render.sh OUTDIR
Window {
    id: win

    readonly property var args: Qt.application.arguments
    readonly property string face: args.indexOf("paper") >= 0 ? "paper" : "walnut"
    readonly property string out: args.indexOf("--out") >= 0 ? args[args.indexOf("--out") + 1] : "/tmp"
    readonly property url fix: Qt.resolvedUrl("../../dev/fixtures/")
    readonly property var day: F.load(fix + "today.json")
    readonly property var ahead: F.load(fix + "ahead.json")
    readonly property date now: new Date(2026, 10, 27, 13, 42)
    readonly property date during: new Date(2026, 10, 27, 14, 30)
    readonly property var review: ({ done: 23, missed: 6, triage: 4, unscheduled: 31, note: "Next week looks heavy on Tuesday (travel + team weekly)." })
    property int job: 0
    property var tk: tokens(1)

    function i18n(s, ...a) { return F.fill(s, a) }
    function i18nc(c, s, ...a) { return F.fill(s, a) }
    function i18np(s, p, n, ...a) { return F.fill(n === 1 ? s : p, [n].concat(a)) }

    function tokens(scale) {
        const t = F.tokens(face === "paper" ? Theme.paper : Theme.walnut, bricolage.name)
        t.s = scale || 1
        t.breathe = 0
        return t
    }

    // [name, component, properties, font scale, box width, box height]
    readonly property var jobs: [
        ["compact-h-event", hC, { day: day }, 1, 760, 34],
        ["compact-h-task", hC, { day: day, phase: 1 }, 1, 760, 34],
        ["compact-h-running", hC, { day: Sc.dayLong(day), now: during }, 1, 760, 34],
        ["compact-h-thin-large-font", hC, { day: day }, 1.5, 760, 24],
        ["compact-v", vC, { day: day }, 1, 56, 420],
        ["compact-v-narrow", vC, { day: Sc.dayCrowded(day) }, 1, 30, 420],
        ["compact-v-tall", vC, { day: Sc.dayCrowded(day) }, 1, 72, 1000],
        ["compact-v-short", vC, { day: day }, 1.5, 56, 130],
        ["tooltip", tipC, { day: day }, 1],
        ["tooltip-long", tipC, { day: Sc.dayLong(day) }, 1],
        ["popup", popC, { day: day }, 1],
        ["popup-waiting", popC, { day: null }, 1],
        ["popup-empty", popC, { day: Sc.dayEmpty(day) }, 1],
        ["popup-long", popC, { day: Sc.dayLong(day) }, 1],
        ["popup-crowded", popC, { day: Sc.dayCrowded(day) }, 1],
        ["popup-offline", popC, { day: Sc.daySync(day, "offline", 1500) }, 1],
        ["popup-signin", popC, { day: Sc.daySync(day, "needs_signin") }, 1],
        ["popup-large-font", popC, { day: day }, 1.5],
        ["not-running", popC, { running: false }, 1, 780, 420],
        ["desktop", deskC, { day: day, ahead: ahead }, 1],
        ["desktop-review", deskC, { day: day, ahead: ahead, review: review }, 1],
        ["desktop-review-large-font", deskC, { day: day, ahead: ahead, review: review }, 1.5],
        ["desktop-waiting", deskC, { day: null, ahead: null }, 1],
        ["desktop-empty", deskC, { day: Sc.dayEmpty(day), ahead: Sc.aheadEmpty(ahead) }, 1],
        ["desktop-stale", deskC, { day: Sc.daySync(day, "stale", 47), ahead: ahead }, 1],
        ["desktop-long", deskC, { day: Sc.dayLong(day), ahead: Sc.aheadLong(ahead) }, 1],
        ["desktop-large-font", deskC, { day: day, ahead: ahead }, 1.5],
        ["desktop-not-running", deskC, { running: false }, 1]
    ]

    width: 1300
    height: 1700
    visible: true
    color: "#4a2e1e"

    FontLoader {
        id: bricolage
        source: "../../build/io.github.tahmidul612.thyme.clock/contents/fonts/BricolageGrotesque.ttf"
    }

    Component { id: hC; CompactHorizontal { tokens: win.tk; width: implicitWidth; height: 28 } }
    Component { id: vC; CompactVertical { tokens: win.tk } }
    Component { id: tipC; ToolTipView { tokens: win.tk } }
    Component { id: popC; PopupView { tokens: win.tk } }
    Component { id: deskC; DesktopView { tokens: win.tk } }

    Rectangle {
        id: box
        color: "#4a2e1e"
        Loader { id: slot }
    }

    Component.onCompleted: run()

    function run() {
        if (job >= jobs.length) {
            Qt.quit()
            return
        }
        const [name, component, props, scale, w, h] = jobs[job]
        slot.sourceComponent = null
        tk = tokens(scale)
        slot.sourceComponent = component
        const v = slot.item
        v.now = win.now
        for (const k in props)
            v[k] = props[k]
        const compact = name.indexOf("compact") === 0
        const bare = compact || name.indexOf("popup") === 0 || name === "not-running"
        const margin = bare ? 0 : 30
        box.color = compact ? "#2d211b" : (name.indexOf("tooltip") === 0 ? v.tokens.surface : "#4a2e1e")
        if (component === vC) {
            v.width = w
            v.height = h
        } else if (component === popC || component === deskC) {
            v.width = Qt.binding(() => w || v.implicitWidth)
            v.height = Qt.binding(() => h || v.implicitHeight)
        }
        slot.x = component === hC ? Qt.binding(() => (box.width - v.width) / 2) : margin
        slot.y = component === hC ? (h - 28) / 2 : margin
        box.width = Qt.binding(() => w || v.width + 2 * margin)
        box.height = Qt.binding(() => h || v.height + 2 * margin)
        shot.restart()
    }

    Timer {
        id: shot
        interval: 350
        onTriggered: box.grabToImage(r => {
            r.saveToFile(win.out + "/" + win.face + "-" + win.jobs[win.job][0] + ".png")
            win.job++
            win.run()
        })
    }
}
