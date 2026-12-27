pragma ComponentBehavior: Bound

import QtQuick

import "Util.js" as Util

// Mini month, Monday first. Busy dots come from DayView.month.busy when the
// daemon sends it; without it the month draws plain.
Column {
    id: month

    property var tokens
    property string todayIso: Util.isoDate(new Date())
    property var busy: []
    property int offset: 0

    readonly property date today: Util.parseDate(todayIso) || new Date()
    readonly property date shown: new Date(today.getFullYear(), today.getMonth() + offset, 1, 12)
    readonly property var cells: Util.monthGrid(shown.getFullYear(), shown.getMonth())
    readonly property var busySet: {
        const s = {}
        for (const d of (busy || []))
            s[d] = true
        return s
    }

    spacing: 2

    Item {
        width: month.width
        height: Math.round(28 * month.tokens.s)

        PText {
            anchors.verticalCenter: parent.verticalCenter
            tokens: month.tokens
            text: Qt.locale().standaloneMonthName(month.shown.getMonth(), Locale.LongFormat) + " " + month.shown.getFullYear()
            size: 14
            font.weight: Font.DemiBold
        }
        Row {
            anchors.right: parent.right
            spacing: 2

            HButton {
                tokens: month.tokens
                kind: "ghost"
                iconPath: "M15 6l-6 6 6 6"
                tip: i18n("Previous month")
                onClicked: month.offset -= 1
            }
            HButton {
                tokens: month.tokens
                kind: "ghost"
                iconPath: "M9 6l6 6-6 6"
                tip: i18n("Next month")
                onClicked: month.offset += 1
            }
        }
    }

    Row {
        Accessible.ignored: true
        Repeater {
            model: 7
            PText {
                required property int index
                width: month.width / 7
                horizontalAlignment: Text.AlignHCenter
                tokens: month.tokens
                text: Qt.locale().standaloneDayName((index + 1) % 7, Locale.NarrowFormat)
                size: 11.5
                color: month.tokens.fg3
            }
        }
    }

    Grid {
        columns: 7
        Repeater {
            model: month.cells

            Item {
                id: cell
                required property var modelData
                readonly property bool isToday: modelData.iso === month.todayIso
                readonly property bool hasDot: !isToday && modelData.inMonth && month.busySet[modelData.iso] === true

                width: month.width / 7
                height: Math.round(33 * month.tokens.s)
                Accessible.role: Accessible.Cell
                Accessible.name: modelData.day + (isToday ? ", " + i18n("today") : "") + (hasDot ? ", " + i18n("busy") : "")

                Rectangle {
                    anchors.centerIn: parent
                    width: Math.min(parent.width, 32 * month.tokens.s)
                    height: width
                    radius: width / 2
                    color: cell.isToday ? month.tokens.accent : "transparent"
                }
                Num {
                    anchors.horizontalCenter: parent.horizontalCenter
                    y: cell.hasDot ? Math.max(0, parent.height * 0.56 - height * 0.6) : (parent.height - height) / 2
                    tokens: month.tokens
                    text: cell.modelData.day
                    size: 13
                    weight: cell.isToday ? Font.DemiBold : Font.Normal
                    color: cell.isToday ? month.tokens.accentInk : (cell.modelData.inMonth ? month.tokens.fg : month.tokens.fg3)
                }
                Rectangle {
                    visible: cell.hasDot
                    anchors.horizontalCenter: parent.horizontalCenter
                    y: parent.height * 0.8
                    width: 4
                    height: 4
                    radius: 2
                    color: month.tokens.accent
                }
            }
        }
    }
}
