pragma ComponentBehavior: Bound

import QtQuick

import "Icons.js" as Icons
import "Phrases.js" as Phrases
import "Util.js" as Util

// Horizontal panel: date, time, and a pill that alternates every 8 s between
// the next event (from 30 min ahead, with a progress underline while it runs)
// and the top-ranked task.
Item {
    id: compact

    property var tokens
    property var day
    property date now: new Date()
    property bool running: true
    property bool showDate: true
    property bool showPill: true
    property color panelFg: "#f0e9de"
    property color panelFg2: "#c0b5a6"

    readonly property var next: day ? day.next : null
    readonly property real inMin: Util.nextIn(next, day, now)
    readonly property real progress: {
        if (!next || isNaN(inMin) || inMin > 0 || next.day_label)
            return -1
        const s = Util.minutes(next.start), e = Util.minutes(next.end)
        return e > s ? Math.max(0, Math.min(1, (Util.nowMinutes(now) - s) / (e - s))) : -1
    }
    readonly property bool eventDue: next !== null && next !== undefined && !isNaN(inMin) && inMin <= 30 && (inMin > 0 || progress >= 0 && progress < 1)
    readonly property var topTask: day && day.ranked && day.ranked.length ? day.ranked[0] : null
    property int phase: 0
    readonly property string pill: {
        if (!running || !showPill)
            return ""
        if (eventDue && topTask)
            return phase === 0 ? "event" : "task"
        return eventDue ? "event" : (topTask ? "task" : "")
    }

    implicitWidth: row.implicitWidth + 20
    implicitHeight: 28
    // Sizes follow the system font, up to what a thin panel can hold.
    readonly property real room: (height > 0 ? height : 28) / tokens.s
    readonly property real textSize: Math.min(12.5, room * 0.5)
    readonly property real pillHeight: Math.min(22 * tokens.s, height > 0 ? height - 2 : 22)

    Accessible.role: Accessible.Button
    Accessible.name: {
        let s = i18n("Clock %1", Util.hhmm(now))
        if (running && eventDue)
            s += ". " + i18n("Next: %1 %2", next.title, Phrases.until(inMin))
        if (running && topTask)
            s += ". " + i18n("Do next: %1", topTask.title)
        return s
    }

    Timer {
        interval: compact.tokens.pillEvery
        running: compact.running && compact.eventDue && compact.topTask !== null && compact.visible
        repeat: true
        onTriggered: compact.phase = 1 - compact.phase
    }

    Row {
        id: row
        anchors.centerIn: parent
        spacing: 10

        PText {
            anchors.verticalCenter: parent.verticalCenter
            visible: compact.showDate
            tokens: compact.tokens
            text: Qt.formatDate(compact.now, "ddd d MMM")
            size: compact.textSize
            color: compact.panelFg2
        }
        Num {
            anchors.verticalCenter: parent.verticalCenter
            tokens: compact.tokens
            text: Util.hhmm(compact.now)
            size: Math.min(16, compact.room * 0.62)
            opticalSize: 16
            weight: Font.Medium
            color: compact.panelFg
        }
        Item {
            id: pillBox
            anchors.verticalCenter: parent.verticalCenter
            visible: compact.pill !== ""
            width: compact.pill === "event" ? eventPill.implicitWidth : taskPill.implicitWidth
            height: compact.pillHeight

            Pill {
                id: eventPill
                active: compact.pill === "event"
                fill: Util.alpha(compact.tokens.accent, 0.2)

                Rectangle {
                    anchors.verticalCenter: parent.verticalCenter
                    width: 6
                    height: 6
                    radius: 3
                    color: compact.tokens.accent
                }
                PText {
                    anchors.verticalCenter: parent.verticalCenter
                    width: Math.min(implicitWidth, 180 * compact.tokens.s)
                    tokens: compact.tokens
                    text: compact.next ? compact.next.title : ""
                    size: compact.textSize
                    color: compact.panelFg
                }
                Num {
                    anchors.verticalCenter: parent.verticalCenter
                    tokens: compact.tokens
                    text: compact.progress >= 0 ? i18n("now") : i18n("%1m", Math.max(0, compact.inMin))
                    size: compact.textSize
                    color: compact.panelFg2
                }

                Rectangle {
                    parent: eventPill
                    visible: compact.progress >= 0
                    anchors.left: parent.left
                    anchors.bottom: parent.bottom
                    anchors.leftMargin: 9
                    width: (parent.width - 18) * Math.max(0, compact.progress)
                    height: 2
                    radius: 1
                    color: compact.tokens.accent
                }
            }

            Pill {
                id: taskPill
                active: compact.pill === "task"
                outline: Util.alpha(compact.tokens.accent, 0.6)

                Icon {
                    anchors.verticalCenter: parent.verticalCenter
                    path: Icons.ring
                    size: 11
                    strokeWidth: 2.6
                    color: compact.topTask && compact.topTask.overdue ? compact.tokens.warn : compact.panelFg
                }
                PText {
                    anchors.verticalCenter: parent.verticalCenter
                    width: Math.min(implicitWidth, 220 * compact.tokens.s)
                    tokens: compact.tokens
                    text: compact.topTask ? i18n("Do next: %1", compact.topTask.title) : ""
                    size: compact.textSize
                    color: compact.panelFg
                }
            }
        }
    }

    component Pill: Rectangle {
        id: pillRoot

        property bool active: false
        property color fill: "transparent"
        property color outline: "transparent"
        default property alias content: inner.data

        implicitWidth: inner.implicitWidth + 18
        width: implicitWidth
        height: compact.pillHeight
        radius: height / 2
        color: fill
        border.width: outline.a > 0 ? 1 : 0
        border.color: outline
        opacity: active ? 1 : 0
        visible: opacity > 0
        transform: Translate { y: pillRoot.active ? 0 : 4; Behavior on y { NumberAnimation { duration: compact.tokens.standard; easing.type: Easing.OutQuint } } }

        Behavior on opacity {
            NumberAnimation { duration: compact.tokens.standard; easing.type: Easing.OutQuint }
        }

        Row {
            id: inner
            anchors.centerIn: parent
            spacing: 6
        }
    }
}
