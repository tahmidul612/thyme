pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Shapes

import "Util.js" as Util

// The Today column of the popup: hour grid, event/task/suggested/busy blocks
// in lanes, and the breathing now line. Join shows on any joinable event
// from 10 min before its start until it ends.
Item {
    id: timeline

    property var tokens
    property var day
    property date now: new Date()
    property var actions
    property bool stale: false

    readonly property real nowMin: Util.nowMinutes(now)
    // Parsed items with their real minutes; the hour range comes from these.
    // Compared as text, so a poll that changes nothing keeps the blocks (and a
    // focused Join button) as they are.
    readonly property string timelineJson: JSON.stringify(day && day.timeline ? day.timeline : [])
    readonly property var items: {
        const src = JSON.parse(timelineJson)
        const out = []
        for (const it of src) {
            const s = Util.minutes(it.start)
            let e = Util.minutes(it.end)
            if (isNaN(s))
                continue
            if (isNaN(e) || e <= s)
                e = s + 15
            out.push(Object.assign({}, it, { s: s, e: e }))
        }
        return out
    }
    readonly property real minBlockPx: 18 * tokens.s
    // Minutes the minimum block height covers; overlap uses the drawn extent,
    // so short back-to-back items split into columns instead of stacking.
    readonly property real minBlockMin: perMin > 0 ? (minBlockPx + 2) / perMin : 15
    readonly property var blocks: Util.layoutLanes(items, it => Math.max(it.e, it.s + minBlockMin))
    readonly property int startHour: {
        let h = 8
        for (const b of items)
            h = Math.min(h, Math.floor(b.s / 60))
        return Math.max(0, Math.min(h, Math.floor(nowMin / 60)))
    }
    readonly property int endHour: {
        let h = 20
        for (const b of items)
            h = Math.max(h, Math.ceil(b.e / 60))
        return Math.min(24, Math.max(h, Math.ceil((nowMin + 1) / 60)))
    }
    readonly property real perMin: height / ((endHour - startHour) * 60)
    readonly property real gutter: 46 * tokens.s

    function yAt(min) {
        return (min - startHour * 60) * perMin
    }

    function joinVisible(b) {
        // Per-item `joinable` (contract), or `next.joinable` for the next event.
        const n = day ? day.next : null
        const joinable = b.joinable === true || (n && n.joinable === true && n.event_id === b.id)
        if (!joinable || b.kind !== "event")
            return false
        return b.s - nowMin <= 10 && nowMin < b.e
    }

    signal failed(string text)

    function join(entry) {
        if (!actions)
            return
        actions.join(entry.id, (ok, answered) => {
            if (answered === false)
                timeline.failed(i18n("Thyme didn't answer, so “%1” may not have opened.", entry.title))
            else if (!ok)
                timeline.failed(i18n("Couldn't open the meeting link for “%1”.", entry.title))
        })
    }

    implicitHeight: 504
    Accessible.role: Accessible.List
    Accessible.name: i18n("Today's timeline")

    Repeater {
        model: timeline.endHour - timeline.startHour + 1

        Item {
            required property int index
            readonly property int hour: timeline.startHour + index
            x: 0
            y: timeline.yAt(hour * 60)
            width: timeline.width
            Accessible.ignored: true

            Num {
                tokens: timeline.tokens
                text: Util.pad(parent.hour % 24)
                size: 12
                color: timeline.tokens.fg3
                y: -height / 2
                width: 40 * timeline.tokens.s
            }
            Rectangle {
                x: timeline.gutter - 6
                width: parent.width - x
                height: 1
                color: timeline.tokens.line
            }
        }
    }

    Repeater {
        model: timeline.blocks

        TimelineBlock {
            required property var modelData
            readonly property real laneWidth: (timeline.width - timeline.gutter - 4) / modelData.lanes

            tokens: timeline.tokens
            entry: modelData
            stale: timeline.stale
            past: modelData.past === true || modelData.e <= timeline.nowMin
            showJoin: timeline.joinVisible(modelData)
            x: timeline.gutter + modelData.lane * laneWidth
            y: timeline.yAt(modelData.s) + 1
            width: laneWidth - (modelData.lanes > 1 ? 4 : 0)
            height: Math.max(timeline.minBlockPx, (modelData.e - modelData.s) * timeline.perMin - 2)
            onJoinClicked: timeline.join(modelData)
        }
    }

    // Now line and its breathing dot.
    Item {
        visible: timeline.nowMin >= timeline.startHour * 60 && timeline.nowMin <= timeline.endHour * 60
        y: timeline.yAt(timeline.nowMin)
        width: timeline.width
        Accessible.role: Accessible.Indicator
        Accessible.name: i18n("Now, %1", Util.hhmm(timeline.now))

        Rectangle {
            x: timeline.gutter - 12
            y: -1
            width: parent.width - x
            height: 2
            color: timeline.tokens.accent
        }
        Rectangle {
            id: nowDot
            x: timeline.gutter - 16
            y: -5
            width: 10
            height: 10
            radius: 5
            color: timeline.tokens.accent

            SequentialAnimation on scale {
                running: timeline.visible && timeline.tokens.breathe > 0
                loops: Animation.Infinite
                NumberAnimation { from: 1; to: 1.35; duration: timeline.tokens.breathe / 2; easing.type: Easing.InOutSine }
                NumberAnimation { from: 1.35; to: 1; duration: timeline.tokens.breathe / 2; easing.type: Easing.InOutSine }
            }
        }
    }
}
