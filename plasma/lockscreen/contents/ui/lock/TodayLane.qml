// Today as a vertical lane: hour rule, routine steps on the left, timeline
// blocks on the right (solid for events and tasks, dashed for suggestions).
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Shapes

Item {
    id: lane

    property var snapshot: ({})
    property int nowMin: 0
    property int endMin: 24 * 60
    readonly property int blockX: 236

    readonly property var allRoutine: Theme.list(snapshot.routine ? snapshot.routine.items : [], 16)
    // Missed occurrences carried over from an earlier day (`day_label` set) are
    // not on today's hour rule; they get their own rows above it.
    readonly property var carried: allRoutine.filter(r => !!r.day_label).slice(0, 3)
    readonly property var routineItems: allRoutine.filter(r => !r.day_label)
    readonly property real carriedHeight: carried.length ? carried.length * 22 + 10 : 0
    readonly property var timeline: Theme.list(snapshot.timeline, 12)

    // Start at 08:00, or earlier (on an even hour) when something starts before.
    readonly property int startMin: {
        let first = 8 * 60
        const all = routineItems.map(r => Theme.toMin(r.time)).concat(timeline.map(t => Theme.toMin(t.start)))
        for (const m of all)
            if (m >= 0 && m < first)
                first = Math.floor(m / 120) * 120
        return first
    }

    function yAt(min) {
        const m = Math.max(startMin, Math.min(endMin, min))
        return carriedHeight + (m - startMin) / (endMin - startMin) * (height - carriedHeight)
    }

    // Routine steps grouped by time, so steps at the same minute share a row.
    readonly property var routineRows: {
        const rows = []
        for (const r of routineItems) {
            const m = Theme.toMin(r.time)
            if (m < 0)
                continue
            const last = rows.length ? rows[rows.length - 1] : null
            if (last && last.min === m)
                last.parts.push(r)
            else
                rows.push({ min: m, parts: [r] })
        }
        return rows
    }

    readonly property int minBlockMin: Math.ceil(20 / Math.max(1, height - carriedHeight) * (endMin - startMin))

    // Blocks with a greedy two-column split when they overlap.
    readonly property var blocks: {
        const out = []
        let colEnd = [-1, -1]
        for (const t of timeline) {
            const s = Theme.toMin(t.start), e = Theme.toMin(t.end)
            if (s < 0)
                continue
            // Short items still draw 18 px tall, so overlap uses the drawn extent.
            const end = Math.max(e > s ? e : s + 15, s + lane.minBlockMin)
            const col = s >= colEnd[0] ? 0 : 1
            colEnd[col] = end
            out.push({ item: t, start: s, end: end, col: col, overlap: false })
        }
        for (const b of out)
            b.overlap = out.some(o => o !== b && o.start < b.end && b.start < o.end)
        return out
    }

    Repeater {
        model: {
            const hs = []
            for (let h = Math.ceil(lane.startMin / 120) * 2; h <= 24; h += 2)
                hs.push(h)
            return hs
        }
        delegate: Item {
            id: hourMark
            required property int modelData
            width: lane.width
            y: lane.yAt(modelData * 60)
            NumText {
                y: -9
                width: 30
                text: String(hourMark.modelData % 24).padStart(2, "0")
                numSize: 13
                color: Theme.fg4
            }
            Rectangle { x: 34; width: parent.width - 34; height: 1; color: Theme.line }
        }
    }

    Rectangle { x: 40; y: lane.carriedHeight; width: 2; height: lane.height - lane.carriedHeight; color: Theme.line }

    Repeater {
        model: lane.carried
        delegate: Row {
            id: carriedRow
            required property var modelData
            required property int index
            x: 34
            y: index * 22
            height: 18
            spacing: 7
            Marker {
                anchors.verticalCenter: parent.verticalCenter
                state_: "missed"
            }
            PlainText {
                id: carriedTitle
                anchors.verticalCenter: parent.verticalCenter
                width: Math.min(implicitWidth, lane.width - 34 - 21 - carriedWhen.implicitWidth)
                text: Theme.title(lane.snapshot, carriedRow.modelData.title, "routine")
                font.pixelSize: 15
                color: Theme.warn
            }
            PlainText {
                id: carriedWhen
                anchors.verticalCenter: parent.verticalCenter
                text: qsTr("%1 %2 · missed").arg(Theme.str(carriedRow.modelData.day_label)).arg(Theme.str(carriedRow.modelData.time)).replace("  ", " ")
                font.pixelSize: 15
                color: Theme.fg3
            }
        }
    }

    Repeater {
        model: lane.routineRows
        delegate: Row {
            id: rrow
            required property var modelData
            x: 34
            y: lane.yAt(modelData.min) - 9
            height: 18
            spacing: 10
            readonly property real partWidth: (lane.blockX - 34 - 12) / modelData.parts.length - 21

            Repeater {
                model: rrow.modelData.parts
                delegate: Row {
                    id: step
                    required property var modelData
                    spacing: 7
                    height: 18
                    Marker {
                        anchors.verticalCenter: parent.verticalCenter
                        state_: String(step.modelData.state)
                    }
                    PlainText {
                        anchors.verticalCenter: parent.verticalCenter
                        width: Math.min(implicitWidth, rrow.partWidth)
                        text: Theme.title(lane.snapshot, step.modelData.title, "routine")
                        font.pixelSize: 15
                        font.strikeout: step.modelData.state === "done"
                        color: step.modelData.state === "done" ? Theme.fg4 : (step.modelData.state === "missed" ? Theme.warn : Theme.fg)
                    }
                }
            }
        }
    }

    Repeater {
        model: lane.blocks
        delegate: Item {
            id: blk
            required property var modelData
            readonly property var it: modelData.item
            readonly property bool suggested: it.kind === "suggested"
            readonly property bool busy: it.kind === "busy"
            readonly property real fullW: lane.width - lane.blockX
            x: lane.blockX + (modelData.overlap && modelData.col === 1 ? fullW / 2 + 2 : 0)
            y: lane.yAt(modelData.start) + 1
            width: modelData.overlap ? fullW / 2 - 2 : fullW
            height: Math.max(18, lane.yAt(modelData.end) - lane.yAt(modelData.start) - 2)

            Rectangle {
                anchors.fill: parent
                visible: !blk.suggested
                radius: 6
                color: blk.busy ? Theme.track : Theme.safeColor(blk.it.color, Theme.calTask)
                border.width: blk.busy ? 0 : 1.5
                border.color: Theme.ink
            }

            Rectangle {
                anchors.fill: parent
                visible: blk.suggested
                radius: 6
                color: Theme.accentSoft
            }

            Shape {
                anchors.fill: parent
                visible: blk.suggested
                preferredRendererType: Shape.CurveRenderer
                ShapePath {
                    strokeColor: Theme.accent
                    strokeWidth: 1.5
                    strokeStyle: ShapePath.DashLine
                    dashPattern: [3, 2]
                    fillColor: "transparent"
                    PathRectangle {
                        x: 0.75; y: 0.75
                        width: blk.width - 1.5; height: blk.height - 1.5
                        radius: 6
                    }
                }
            }

            PlainText {
                x: 9
                width: parent.width - 18
                height: Math.min(parent.height, 26)
                verticalAlignment: Text.AlignVCenter
                text: Theme.title(lane.snapshot, blk.it.title, blk.it.kind)
                font.pixelSize: 14
                font.weight: Font.DemiBold
                color: blk.suggested ? Theme.accent : (blk.busy ? Theme.fg3 : Theme.blockInk)
            }
        }
    }

    // Now marker.
    Item {
        visible: lane.nowMin >= lane.startMin && lane.nowMin <= lane.endMin
        y: lane.yAt(lane.nowMin)
        width: lane.width
        Rectangle { x: 30; y: -1; width: parent.width - 30; height: 2; color: Theme.accent }
        Rectangle { x: 35; y: -6; width: 12; height: 12; radius: 6; color: Theme.accent }
    }
}
