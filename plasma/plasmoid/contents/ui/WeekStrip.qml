pragma ComponentBehavior: Bound

import QtQuick

import "Util.js" as Util

// Seven days: weekday, date, a load bar, and done/missed for past days.
Item {
    id: strip

    property var tokens
    property var week: []
    property var aheadDays: []
    property bool stale: false
    property real topPadding: 0

    readonly property var aheadByDate: {
        const m = {}
        for (const d of (aheadDays || []))
            m[d.date] = d
        return m
    }
    readonly property int todayIndex: week.findIndex(w => w.is_today)

    readonly property real cellHeight: probe.implicitHeight + 16

    implicitHeight: topPadding + cellHeight
    visible: week.length > 0

    // One cell's worth of content, to size the row for the current fonts.
    Column {
        id: probe
        visible: false
        spacing: 4
        PText { tokens: strip.tokens; text: "0"; size: 11.5 }
        Num { tokens: strip.tokens; text: "0"; size: 18 }
        Item { width: 1; height: 46 }
        Num { tokens: strip.tokens; text: "0"; size: 11.5 }
    }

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
                        if (!modelData.done && !modelData.missed)
                            return ""
                        let s = i18n("%1 ✓", modelData.done)
                        if (modelData.missed > 0)
                            s += " " + i18n("%1 ✗", modelData.missed)
                        return s
                    }
                    const a = strip.aheadByDate[modelData.date]
                    return a && a.load_label ? a.load_label.split(" · ")[0] : ""
                }

                width: (strip.width - 6 * 6) / 7
                height: strip.cellHeight
                radius: 10
                color: today ? strip.tokens.accentSoft : "transparent"
                border.width: today ? 1.5 : 0
                border.color: strip.tokens.accent
                Accessible.role: Accessible.ListItem
                Accessible.name: {
                    let s = modelData.dow + " " + modelData.day + ", " + i18n("load %1 percent", modelData.load_pct)
                    if (past)
                        s += ", " + i18n("%1 done, %2 missed", modelData.done, modelData.missed)
                    else if (stat)
                        s += ", " + stat
                    return s
                }

                Column {
                    anchors.horizontalCenter: parent.horizontalCenter
                    y: 8
                    spacing: 4

                    PText {
                        anchors.horizontalCenter: parent.horizontalCenter
                        tokens: strip.tokens
                        text: cell.modelData.dow
                        size: 11.5
                        color: cell.today ? strip.tokens.accentText : strip.tokens.fg3
                    }
                    Num {
                        anchors.horizontalCenter: parent.horizontalCenter
                        tokens: strip.tokens
                        text: cell.modelData.day
                        size: 18
                        weight: cell.today ? Font.Bold : Font.Medium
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
                            color: cell.past ? strip.tokens.fg3 : (strip.stale ? Util.faded(strip.tokens.accent) : strip.tokens.accent)
                            opacity: cell.past ? 0.7 : 1
                        }
                    }
                    Num {
                        anchors.horizontalCenter: parent.horizontalCenter
                        tokens: strip.tokens
                        text: cell.stat
                        size: 11.5
                        width: cell.width - 4
                        horizontalAlignment: Text.AlignHCenter
                        fontSizeMode: Text.HorizontalFit
                        minimumPixelSize: 9
                        elide: Text.ElideRight
                        color: cell.past && cell.modelData.missed > 0 ? strip.tokens.warn : strip.tokens.fg3
                    }
                }
            }
        }
    }
}
