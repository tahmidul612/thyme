pragma ComponentBehavior: Bound

import QtQuick

import "Util.js" as Util

// Seven days: weekday, date, a load bar, and done/missed for past days.
Item {
    id: strip

    property var tokens
    property var week: []
    property var aheadDays: []
    property real topPadding: 0

    readonly property var aheadByDate: {
        const m = {}
        for (const d of (aheadDays || []))
            m[d.date] = d
        return m
    }
    readonly property int todayIndex: week.findIndex(w => w.is_today)

    implicitHeight: topPadding + 126
    visible: week.length > 0

    Row {
        y: strip.topPadding
        spacing: 6

        Repeater {
            model: strip.week

            Rectangle {
                id: cell
                required property var modelData
                required property int index
                readonly property bool today: modelData.is_today === true
                readonly property bool past: strip.todayIndex >= 0 && index < strip.todayIndex
                readonly property string stat: {
                    if (today)
                        return i18n("today")
                    if (past) {
                        let s = i18n("%1 ✓", modelData.done)
                        if (modelData.missed > 0)
                            s += " " + i18n("%1 ✗", modelData.missed)
                        return s
                    }
                    const a = strip.aheadByDate[modelData.date]
                    return a && a.load_label ? a.load_label.split(" · ")[0] : ""
                }

                width: (strip.width - 6 * 6) / 7
                height: 126
                radius: 10
                color: today ? strip.tokens.accentSoft : "transparent"
                border.width: today ? 1.5 : 0
                border.color: strip.tokens.accent
                Accessible.role: Accessible.ListItem
                Accessible.name: modelData.dow + " " + modelData.day + ", " + i18n("load %1 percent", modelData.load_pct) + (stat ? ", " + stat : "")

                Column {
                    anchors.horizontalCenter: parent.horizontalCenter
                    y: 8
                    spacing: 4

                    PText {
                        anchors.horizontalCenter: parent.horizontalCenter
                        tokens: strip.tokens
                        text: cell.modelData.dow
                        size: 11.5
                        color: cell.today ? strip.tokens.accent : strip.tokens.fg3
                    }
                    Num {
                        anchors.horizontalCenter: parent.horizontalCenter
                        tokens: strip.tokens
                        text: cell.modelData.day
                        size: 18
                        font.weight: cell.today ? Font.Bold : Font.Medium
                    }
                    Rectangle {
                        anchors.horizontalCenter: parent.horizontalCenter
                        width: 10
                        height: 46
                        radius: 5
                        color: strip.tokens.track
                        Rectangle {
                            anchors.bottom: parent.bottom
                            width: parent.width
                            height: parent.height * Math.max(0, Math.min(100, cell.modelData.load_pct)) / 100
                            radius: 5
                            color: cell.past ? strip.tokens.fg3 : strip.tokens.accent
                            opacity: cell.past ? 0.5 : 1
                        }
                    }
                    Num {
                        anchors.horizontalCenter: parent.horizontalCenter
                        tokens: strip.tokens
                        text: cell.stat
                        size: 11.5
                        color: cell.past && cell.modelData.missed > 0 ? strip.tokens.warn : strip.tokens.fg3
                    }
                }
            }
        }
    }
}
