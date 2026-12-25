pragma ComponentBehavior: Bound

import QtQuick

import "Util.js" as Util

// Vertical panel: HH over MM, a day rail filling the spare height (routine in
// sage, tasks in terracotta, past dimmed, an accent now tick), then the task
// count with an overdue dot.
Item {
    id: vcompact

    property var tokens
    property var day
    property date now: new Date()
    property bool running: true
    property bool showRail: true
    property bool showCount: true
    property color panelFg: "#f0e9de"
    property color railTrack: "#40ffffff"

    readonly property int railStart: 8 * 60
    readonly property int railEnd: 24 * 60
    readonly property real nowMin: Util.nowMinutes(now)
    readonly property var segments: {
        const out = []
        if (!day)
            return out
        for (const r of (day.routine && day.routine.items ? day.routine.items : [])) {
            if (r.day_label) // carried over from an earlier day: not on today's rail
                continue
            const s = Util.minutes(r.time)
            if (!isNaN(s))
                out.push({ s: s, e: s + 30, kind: "routine" })
        }
        for (const t of (day.timeline || [])) {
            if (t.kind !== "task")
                continue
            const s = Util.minutes(t.start), e = Util.minutes(t.end)
            if (!isNaN(s))
                out.push({ s: s, e: isNaN(e) || e <= s ? s + 30 : e, kind: "task" })
        }
        return out
    }
    readonly property var ranked: day && day.ranked ? day.ranked : []
    readonly property int taskCount: ranked.length + (day && day.folded ? day.folded : 0)
    readonly property bool anyOverdue: ranked.some(t => t.overdue)

    implicitWidth: 50
    Accessible.role: Accessible.Button
    Accessible.name: {
        let s = i18n("Thyme %1", Util.hhmm(now))
        if (!running || !day)
            return s
        if (day.routine)
            s += ", " + i18n("routine %1 of %2", day.routine.done, day.routine.total)
        if (day && day.routine && day.routine.missed)
            s += ", " + i18np("%1 missed", "%1 missed", day.routine.missed)
        s += ", " + i18np("%1 task", "%1 tasks", taskCount)
        if (anyOverdue)
            s += ", " + i18n("some overdue")
        return s
    }

    Column {
        id: clock
        anchors.horizontalCenter: parent.horizontalCenter
        y: 8
        spacing: -2

        Num {
            anchors.horizontalCenter: parent.horizontalCenter
            tokens: vcompact.tokens
            text: Util.pad(vcompact.now.getHours())
            size: Math.min(24, vcompact.width * 0.46 / vcompact.tokens.s)
            opticalSize: 24
            color: vcompact.panelFg
        }
        Num {
            anchors.horizontalCenter: parent.horizontalCenter
            tokens: vcompact.tokens
            text: Util.pad(vcompact.now.getMinutes())
            size: Math.min(24, vcompact.width * 0.46 / vcompact.tokens.s)
            opticalSize: 24
            color: vcompact.panelFg
        }
    }

    Rectangle {
        id: rail
        visible: vcompact.showRail && vcompact.running && height > 24
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.top: clock.bottom
        anchors.topMargin: 12
        anchors.bottom: count.visible ? count.top : parent.bottom
        anchors.bottomMargin: 12
        width: 8
        radius: 4
        color: vcompact.railTrack

        readonly property real span: vcompact.railEnd - vcompact.railStart

        Repeater {
            model: vcompact.segments
            Rectangle {
                required property var modelData
                readonly property real f0: Math.max(0, (modelData.s - vcompact.railStart) / rail.span)
                readonly property real f1: Math.min(1, (modelData.e - vcompact.railStart) / rail.span)
                visible: f1 > f0
                width: rail.width
                y: f0 * rail.height
                height: Math.max(2, (f1 - f0) * rail.height - 2)
                radius: 2
                color: modelData.kind === "task" ? vcompact.tokens.calTask : Util.alpha(vcompact.tokens.ok, 0.7)
                opacity: modelData.e <= vcompact.nowMin ? 0.4 : 1
            }
        }
        Rectangle {
            readonly property real f: (vcompact.nowMin - vcompact.railStart) / rail.span
            visible: f >= 0 && f <= 1
            x: (rail.width - width) / 2
            y: f * rail.height - 1
            width: Math.min(22, vcompact.width - 6)
            height: 2
            radius: 1
            color: vcompact.tokens.accent
        }
    }

    // One line when it fits, else the dot sits under the number.
    Grid {
        id: count
        columns: vcompact.width >= 44 ? 2 : 1
        horizontalItemAlignment: Grid.AlignHCenter
        verticalItemAlignment: Grid.AlignVCenter
        visible: vcompact.showCount && vcompact.running && vcompact.day !== null
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: 8
        spacing: 4

        Num {
            tokens: vcompact.tokens
            text: vcompact.taskCount > 99 ? "99+" : vcompact.taskCount
            size: Math.min(14, vcompact.width * 0.4 / vcompact.tokens.s)
            color: vcompact.panelFg
        }
        Rectangle {
            visible: vcompact.anyOverdue
            width: 6
            height: 6
            radius: 3
            color: vcompact.tokens.warn
        }
    }
}
