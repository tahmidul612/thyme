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

    // Routine steps grouped into rows: steps too close to draw apart share one.
    // A crowded row shows its two most relevant steps and counts the rest.
    readonly property var routineRows: {
        const rows = []
        for (const r of routineItems) {
            const m = Theme.toMin(r.time)
            if (m < 0)
                continue
            const last = rows.length ? rows[rows.length - 1] : null
            if (last && (last.min === m || Math.abs(yAt(m) - yAt(last.min)) < 16))
                last.parts.push(r)
            else
                rows.push({ min: m, parts: [r], more: 0 })
        }
        const weight = { next: 0, missed: 1, upcoming: 2, done: 3 }
        const w = r => weight[r.state] === undefined ? 2 : weight[r.state]
        for (const row of rows) {
            if (row.parts.length > 2) {
                const keep = row.parts.slice().sort((a, b) => w(a) - w(b)).slice(0, 2)
                row.more = row.parts.length - 2
                row.parts = row.parts.filter(p => keep.indexOf(p) >= 0)
            }
        }
        return rows
    }

    readonly property int minBlockMin: Math.ceil(20 / Math.max(1, height - carriedHeight) * (endMin - startMin))

    // Overlapping blocks share the width in as many columns as they need.
    readonly property var blocks: {
        const out = []
        for (const t of timeline) {
            const s = Theme.toMin(t.start), e = Theme.toMin(t.end)
            if (s < 0)
                continue
            // Short items still draw 18 px tall, so overlap uses the drawn extent.
            out.push({ item: t, start: s, end: Math.max(e > s ? e : s + 15, s + lane.minBlockMin), col: 0, cols: 1 })
        }
        out.sort((a, b) => a.start - b.start)
        let group = [], groupEnd = -1, colEnds = []
        for (const b of out) {
            if (b.start >= groupEnd) {
                group = []
                colEnds = []
            }
            let col = colEnds.findIndex(end => end <= b.start)
            if (col < 0)
                col = colEnds.length
            colEnds[col] = b.end
            b.col = col
            group.push(b)
            groupEnd = Math.max(group.length > 1 ? groupEnd : -1, b.end)
            for (const g of group)
                g.cols = colEnds.length
        }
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
                color: Theme.fg3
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
            readonly property real partWidth: (lane.blockX - 34 - 12) / modelData.parts.length - 21 - (modelData.more > 0 ? 18 : 0)

            // Of two steps, a short one leaves its spare width to the other.
            property var natural: ({})
            function report(index, w) {
                natural = Object.assign({}, natural, { [index]: w })
            }
            function widthFor(index) {
                const other = modelData.parts.length === 2 ? natural[1 - index] : undefined
                return other === undefined ? partWidth : Math.max(partWidth, 2 * partWidth - other)
            }

            Repeater {
                model: rrow.modelData.parts
                delegate: Row {
                    id: step
                    required property var modelData
                    required property int index
                    readonly property real textWidth: stepTitle.implicitWidth
                    onTextWidthChanged: rrow.report(index, textWidth)
                    spacing: 7
                    height: 18
                    Marker {
                        anchors.verticalCenter: parent.verticalCenter
                        state_: String(step.modelData.state)
                    }
                    PlainText {
                        id: stepTitle
                        anchors.verticalCenter: parent.verticalCenter
                        width: Math.min(implicitWidth, rrow.widthFor(step.index))
                        text: Theme.title(lane.snapshot, step.modelData.title, "routine")
                        font.pixelSize: 15
                        font.strikeout: step.modelData.state === "done"
                        color: step.modelData.state === "done" ? Theme.fg3 : (step.modelData.state === "missed" ? Theme.warn : Theme.fg)
                    }
                }
            }

            PlainText {
                visible: rrow.modelData.more > 0
                anchors.verticalCenter: parent.verticalCenter
                text: "+" + rrow.modelData.more
                font.pixelSize: 15
                color: Theme.fg3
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
            readonly property string fill: Theme.safeColor(it.color, "#ea9764")
            readonly property real fullW: lane.width - lane.blockX
            x: lane.blockX + modelData.col * (fullW + 4) / modelData.cols
            y: lane.yAt(modelData.start) + 1
            width: (fullW + 4) / modelData.cols - 4
            height: Math.max(18, lane.yAt(modelData.end) - lane.yAt(modelData.start) - 2)

            Rectangle {
                anchors.fill: parent
                visible: !blk.suggested
                radius: 6
                color: blk.busy ? Theme.track : blk.fill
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
                color: blk.suggested ? Theme.accent : (blk.busy ? Theme.fg3 : Theme.inkOn(blk.fill))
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
