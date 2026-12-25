// Lock, Ahead: headline and summary, then up to three day columns.
pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: ahead

    property var snapshot: ({})
    property bool shown: true
    property bool dimmed: false
    property bool stale: false
    property bool reduceMotion: false

    opacity: shown ? (dimmed ? Theme.asideOpacity : 1) : 0
    visible: opacity > 0
    Behavior on opacity {
        NumberAnimation { duration: ahead.reduceMotion ? 0 : Theme.fade; easing.type: Easing.InOutSine }
    }

    readonly property var aheadData: snapshot.ahead || ({})
    readonly property var days: Theme.list(aheadData.days, 3)
    readonly property var allDay: Theme.list(snapshot.all_day, 1)

    Column {
        id: head
        x: 72
        y: 64
        width: Theme.canvasWidth - 144 - (chip.visible ? chip.width + 40 : 0)
        spacing: 0

        Row {
            spacing: 14
            PlainText {
                id: headLabel
                text: qsTr("AHEAD")
                font.pixelSize: 14
                font.weight: Font.DemiBold
                font.letterSpacing: 1.7
                color: Theme.fg3
            }
            PlainText {
                visible: ahead.stale
                anchors.baseline: headLabel.baseline
                text: qsTr("Not synced recently")
                font.pixelSize: 15
                color: Theme.fg3
            }
        }
        PlainText {
            width: parent.width
            topPadding: 10
            text: Theme.str(ahead.aheadData.range_label)
            font.pixelSize: 54
            font.weight: Font.DemiBold
        }
        PlainText {
            width: parent.width
            topPadding: 12
            visible: Theme.showTitles(ahead.snapshot)
            text: Theme.str(ahead.aheadData.summary)
            font.pixelSize: 20
            color: Theme.fg2
            wrapMode: Text.Wrap
            maximumLineCount: 2
        }
    }

    Rectangle {
        id: chip
        visible: ahead.allDay.length > 0
        anchors.right: parent.right
        anchors.rightMargin: 72
        anchors.bottom: head.bottom
        width: Math.min(420, chipText.implicitWidth + 44)
        height: 32
        radius: 16
        color: Theme.track
        Rectangle { x: 14; anchors.verticalCenter: parent.verticalCenter; width: 8; height: 8; radius: 4; color: Theme.calHome }
        PlainText {
            id: chipText
            x: 30
            width: parent.width - 44
            anchors.verticalCenter: parent.verticalCenter
            text: ahead.allDay.length ? Theme.title(ahead.snapshot, ahead.allDay[0], "allday") : ""
            font.pixelSize: 16
            color: Theme.fg2
        }
    }

    PlainText {
        visible: ahead.days.length === 0
        x: 72
        anchors.top: head.bottom
        anchors.topMargin: 56
        text: qsTr("The next days aren’t available yet")
        font.pixelSize: 20
        color: Theme.fg2
    }

    Row {
        id: dayRow
        x: 72
        anchors.top: head.bottom
        anchors.topMargin: 56
        spacing: 52
        readonly property real colWidth: (Theme.canvasWidth - 144 - 2 * 52) / 3

        Repeater {
            model: ahead.days
            delegate: Column {
                id: day
                required property var modelData
                width: dayRow.colWidth
                spacing: 9
                readonly property int load: Math.max(0, Math.min(100, Number(modelData.load_pct) || 0))

                Item {
                    width: parent.width
                    height: name.implicitHeight + 10
                    PlainText {
                        id: name
                        width: parent.width - short.implicitWidth - 12
                        text: Theme.str(day.modelData.label)
                        font.pixelSize: 26
                        font.weight: Font.DemiBold
                    }
                    NumText {
                        id: short
                        anchors.right: parent.right
                        anchors.baseline: name.baseline
                        text: Theme.str(day.modelData.short)
                        numSize: 17
                        color: Theme.fg3
                    }
                    Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1.5; color: Theme.line }
                }

                Rectangle {
                    width: parent.width
                    height: 7
                    radius: 4
                    color: Theme.track
                    Rectangle {
                        width: parent.width * day.load / 100
                        height: parent.height
                        radius: 4
                        color: day.load >= 40 ? Theme.accent : Theme.ok
                    }
                }

                PlainText {
                    width: parent.width
                    text: Theme.str(day.modelData.load_label)
                    font.pixelSize: 15
                    color: Theme.fg3
                }

                Repeater {
                    model: Theme.list(day.modelData.items, 6)
                    delegate: Item {
                        id: entry
                        required property var modelData
                        width: day.width
                        height: itemTitle.implicitHeight
                        readonly property bool isTask: entry.modelData.kind === "task"
                        NumText {
                            width: 58
                            anchors.baseline: itemTitle.baseline
                            text: Theme.str(entry.modelData.time)
                            numSize: 17
                            color: Theme.fg3
                        }
                        Rectangle {
                            x: 58
                            anchors.verticalCenter: itemTitle.verticalCenter
                            width: 10; height: 10
                            radius: entry.isTask ? 2 : 5
                            color: entry.isTask ? Theme.calTask : (entry.modelData.kind === "bin" ? Theme.calWork : Theme.calHome)
                        }
                        PlainText {
                            id: itemTitle
                            x: 77
                            width: parent.width - 77
                            text: Theme.title(ahead.snapshot, entry.modelData.title, entry.modelData.kind)
                            font.pixelSize: 17
                        }
                    }
                }

                PlainText {
                    visible: Theme.list(day.modelData.items, 1).length === 0
                    text: qsTr("Nothing planned")
                    font.pixelSize: 17
                    color: Theme.fg3
                }

                PlainText {
                    visible: text.length > 0
                    width: parent.width
                    topPadding: 4
                    text: Theme.str(day.modelData.routine_summary)
                    font.pixelSize: 15
                    color: Theme.fg3
                }
            }
        }
    }
}
