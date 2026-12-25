// Lock, Today: clock, next card and routine count | the day lane | ranked top 5.
pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: today

    property var snapshot: ({})
    property string clock: "00:00"
    property int nowMin: 0
    property bool stale: false
    property bool shown: true
    property bool reduceMotion: false

    opacity: shown ? 1 : 0
    visible: opacity > 0
    Behavior on opacity {
        NumberAnimation { duration: today.reduceMotion ? 0 : Theme.fade; easing.type: Easing.InOutSine }
    }

    readonly property var next: snapshot.next || null
    // The daemon's minimal snapshot carries no day at all; don't call that "free".
    readonly property bool known: next !== null || (snapshot.timeline !== undefined && snapshot.timeline !== null)
    readonly property bool nextToday: next !== null && !next.day_label
    readonly property real nextIn: Theme.minutesUntilNext(snapshot, nowMin)
    readonly property var routine: snapshot.routine || ({})
    readonly property var ranked: Theme.list(snapshot.ranked, 5)

    // The two timeline items after the next event, for the "Then …" line.
    readonly property var thenItems: {
        if (!next || !nextToday)
            return []
        const after = Theme.toMin(next.end) >= 0 ? Theme.toMin(next.end) : Theme.toMin(next.start)
        return Theme.list(snapshot.timeline, 12)
            .filter(t => t.kind !== "busy" && Theme.toMin(t.start) >= after)
            .slice(0, 2)
    }

    // ── Column 1: clock and the next card ──────────────────────
    Column {
        id: col1
        x: 68
        y: 60
        width: 400
        spacing: 0

        NumText {
            text: today.clock
            numSize: 140
            numWeight: 250
            font.letterSpacing: -4
            lineHeight: 0.84
            elide: Text.ElideNone
        }

        Item { width: 1; height: 16 }

        PlainText {
            width: parent.width
            text: Theme.str(today.snapshot.date_label)
            font.pixelSize: 21
            font.weight: Font.Medium
            color: Theme.fg2
        }

        PlainText {
            visible: today.stale
            width: parent.width
            topPadding: 4
            text: qsTr("Not synced recently")
            font.pixelSize: 15
            color: Theme.fg3
        }

        Repeater {
            model: Theme.list(today.snapshot.all_day, 2)
            delegate: Item {
                id: allDayChip
                required property var modelData
                width: chip.width
                height: 40
                Rectangle {
                    id: chip
                    y: 10
                    width: Math.min(col1.width, chipText.implicitWidth + 42)
                    height: 30
                    radius: 15
                    color: Theme.track
                    Rectangle { x: 13; anchors.verticalCenter: parent.verticalCenter; width: 8; height: 8; radius: 4; color: Theme.calHome }
                    PlainText {
                        id: chipText
                        x: 29
                        width: parent.width - 42
                        anchors.verticalCenter: parent.verticalCenter
                        text: Theme.title(today.snapshot, allDayChip.modelData, "allday")
                        font.pixelSize: 15
                        color: Theme.fg2
                    }
                }
            }
        }

        Item { width: 1; height: 30 }

        Rectangle {
            visible: today.known
            width: parent.width
            height: nextCol.implicitHeight + 40
            radius: 14
            color: Theme.accentSoft
            border.width: 1.5
            border.color: Theme.accent

            Column {
                id: nextCol
                x: 22
                y: 20
                width: parent.width - 44
                spacing: 2

                Row {
                    spacing: 0
                    PlainText {
                        id: nextLead
                        text: today.next ? qsTr("Next · ") : qsTr("Nothing else scheduled")
                        font.pixelSize: 16
                        color: Theme.fg2
                    }
                    NumText {
                        visible: today.next !== null
                        anchors.baseline: nextLead.baseline
                        // A next event on another day is never "now"; its day shows in the time row.
                        text: isNaN(today.nextIn) ? ""
                              : today.nextIn > 0 ? (today.nextIn < 60 ? qsTr("in %1 min").arg(today.nextIn)
                                                    : qsTr("in %1 h %2").arg(Math.floor(today.nextIn / 60)).arg(String(today.nextIn % 60).padStart(2, "0")))
                              : (today.nextToday ? qsTr("now") : Theme.str(today.next.day_label))
                        numSize: 16
                        numWeight: 600
                        color: Theme.accent
                    }
                }
                PlainText {
                    width: parent.width
                    topPadding: 2
                    text: today.next ? Theme.title(today.snapshot, today.next.title, "event") : qsTr("Free for the rest of the day")
                    font.pixelSize: 40
                    font.weight: Font.DemiBold
                    wrapMode: Text.Wrap
                    maximumLineCount: 2
                    lineHeight: 1.1
                }
                NumText {
                    visible: today.next !== null
                    text: Theme.span(today.next)
                    numSize: 17
                    color: Theme.fg2
                }
            }
        }

        Item { width: 1; height: 22 }

        Repeater {
            model: today.thenItems
            delegate: Row {
                id: thenRow
                required property var modelData
                required property int index
                width: col1.width
                readonly property bool fits: modelData.kind === "suggested" && modelData.end
                readonly property string lead: index === 0 ? qsTr("Then ") : qsTr("and ")
                readonly property string tail: fits
                    ? qsTr(" fits %1–%2").arg(Theme.str(modelData.start)).arg(Theme.str(modelData.end))
                    : qsTr(" at %1").arg(Theme.str(modelData.start))
                PlainText { id: leadT; text: parent.lead; font.pixelSize: 17; color: Theme.fg2; lineHeight: 1.5 }
                PlainText {
                    width: Math.min(implicitWidth, col1.width - leadT.implicitWidth - tailT.implicitWidth)
                    text: Theme.title(today.snapshot, thenRow.modelData.title, thenRow.modelData.kind)
                    font.pixelSize: 17
                    lineHeight: 1.5
                }
                PlainText { id: tailT; text: parent.tail; font.pixelSize: 17; color: Theme.fg2; lineHeight: 1.5 }
            }
        }

        Item { width: 1; height: 22 }

        Row {
            visible: Number(today.routine.total) > 0
            spacing: 10
            NumText {
                anchors.baseline: rLabel.baseline
                text: Number(today.routine.done || 0) + "/" + Number(today.routine.total || 0)
                numSize: 22
                numWeight: 600
            }
            PlainText {
                id: rLabel
                text: qsTr("routine done")
                font.pixelSize: 16
                color: Theme.fg2
            }
            PlainText {
                visible: Number(today.routine.missed) > 0
                anchors.baseline: rLabel.baseline
                text: qsTr("· %1 missed").arg(Number(today.routine.missed))
                font.pixelSize: 16
                color: Theme.warn
            }
        }
    }

    // ── Column 2: the day lane ─────────────────────────────────
    PlainText {
        x: 512
        y: 60
        text: qsTr("TODAY")
        font.pixelSize: 14
        font.weight: Font.DemiBold
        font.letterSpacing: 1.7
        color: Theme.fg3
    }

    TodayLane {
        x: 512
        y: 60 + 14 + 20
        width: 400
        height: 612
        snapshot: today.snapshot
        nowMin: today.nowMin
    }

    // ── Column 3: drift alert and ranked tasks ─────────────────
    Column {
        x: 956
        y: 60
        width: Theme.canvasWidth - 68 - x
        spacing: 0

        PlainText {
            text: qsTr("DO NEXT")
            font.pixelSize: 14
            font.weight: Font.DemiBold
            font.letterSpacing: 1.7
            color: Theme.fg3
        }

        Item { width: 1; height: 12; visible: alert.visible }

        Rectangle {
            id: alert
            visible: Theme.str(today.snapshot.drift_alert).length > 0
            width: parent.width
            height: alertText.implicitHeight + 24
            radius: 12
            color: Theme.warnSoft

            // Clock glyph: the alert never relies on colour alone.
            Rectangle {
                x: 14
                anchors.verticalCenter: parent.verticalCenter
                width: 19; height: 19; radius: 9.5
                color: "transparent"
                border.width: 2.2
                border.color: Theme.warn
                Rectangle { x: 8.4; y: 4; width: 2.2; height: 6.5; radius: 1; color: Theme.warn }
                Rectangle { x: 8.4; y: 8.5; width: 5; height: 2.2; radius: 1; color: Theme.warn }
            }
            PlainText {
                id: alertText
                x: 43
                width: parent.width - 57
                anchors.verticalCenter: parent.verticalCenter
                text: Theme.showTitles(today.snapshot) ? Theme.str(today.snapshot.drift_alert) : qsTr("A routine step is overdue")
                font.pixelSize: 16
                wrapMode: Text.Wrap
                maximumLineCount: 2
            }
        }

        Item { width: 1; height: 8 }

        Repeater {
            model: today.ranked
            delegate: RankRow {
                required property var modelData
                required property int index
                width: parent.width
                rank: String(Number(modelData.rank) || index + 1).padStart(2, "0")
                title: Theme.title(today.snapshot, modelData.title, "task")
                reason: Theme.showTitles(today.snapshot) ? Theme.str(modelData.reason) : ""
                warn: modelData.warn === true
                first: index === 0
            }
        }

        PlainText {
            visible: Number(today.snapshot.folded) > 0
            topPadding: 8
            text: qsTr("+%1 folded into later days").arg(Number(today.snapshot.folded))
            font.pixelSize: 15
            color: Theme.fg3
        }

        PlainText {
            visible: today.known && today.ranked.length === 0
            topPadding: 14
            text: qsTr("Nothing ranked for today")
            font.pixelSize: 17
            color: Theme.fg3
        }
    }
}
