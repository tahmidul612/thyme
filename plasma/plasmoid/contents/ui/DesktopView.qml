pragma ComponentBehavior: Bound

import QtQuick

import "Icons.js" as Icons
import "Util.js" as Util

// The desktop widget: the pinned card with Ahead and the week.
Card {
    id: desk

    property var day
    property var ahead
    property date now: new Date()
    property var actions
    property bool running: true

    readonly property var next: day ? day.next : null
    readonly property int inMin: Util.nextIn(next, day, now)
    readonly property var routine: day && day.routine ? day.routine : null
    readonly property var days: ahead && ahead.days ? ahead.days.slice(0, 3) : []
    readonly property bool lightAhead: days.some(d => d.load_pct < 40)
    readonly property int weekMissed: (ahead && ahead.week ? ahead.week : []).reduce((n, w) => n + (w.missed || 0), 0)

    implicitWidth: 500
    implicitHeight: (running ? deskBody.implicitHeight : idle.implicitHeight) + padTop + padBottom
    padTop: 28
    padBottom: 20

    NotRunning {
        id: idle
        visible: !desk.running
        width: parent.width
        tokens: desk.tokens
    }

    Column {
        id: deskBody
        visible: desk.running
        width: parent.width
        spacing: 0

        // Heading and the next event.
        Item {
            width: parent.width
            height: 22

            PText {
                anchors.baseline: parent.bottom
                anchors.baselineOffset: -5
                tokens: desk.tokens
                text: i18n("Ahead").toUpperCase()
                size: 13
                font.weight: Font.DemiBold
                font.letterSpacing: 13 * 0.12
                color: desk.tokens.fg3
                Accessible.role: Accessible.Heading
            }
            Row {
                anchors.right: parent.right
                anchors.bottom: parent.bottom
                anchors.bottomMargin: 1
                spacing: 4
                visible: desk.next !== null && desk.next !== undefined
                Accessible.role: Accessible.StaticText
                Accessible.name: desk.next ? i18n("Next: %1 in %2 min", desk.next.title, desk.inMin) : ""

                PText {
                    tokens: desk.tokens
                    text: i18n("Next:")
                    size: 13.5
                    color: desk.tokens.fg2
                }
                PText {
                    tokens: desk.tokens
                    width: Math.min(implicitWidth, 220)
                    text: desk.next ? desk.next.title : ""
                    size: 13.5
                    font.weight: Font.DemiBold
                }
                Num {
                    tokens: desk.tokens
                    // A next event on another day shows its day and time, never "now".
                    text: desk.next && desk.next.day_label ? Util.nextWhen(desk.next)
                          : (isNaN(desk.inMin) ? "" : (desk.inMin > 0 ? i18n("in %1 min", desk.inMin) : i18n("now")))
                    size: 13.5
                    color: desk.tokens.accent
                }
            }
        }

        WeekStrip {
            width: parent.width
            topPadding: 16
            tokens: desk.tokens
            week: desk.ahead && desk.ahead.week ? desk.ahead.week : []
            aheadDays: desk.ahead && desk.ahead.days ? desk.ahead.days : []
        }

        // Routine today and Catch up.
        Item {
            visible: desk.routine !== null
            width: parent.width
            height: 46

            Row {
                anchors.verticalCenter: parent.verticalCenter
                anchors.verticalCenterOffset: 4
                spacing: 10
                Num {
                    anchors.verticalCenter: parent.verticalCenter
                    tokens: desk.tokens
                    text: desk.routine ? desk.routine.done + "/" + desk.routine.total : ""
                    size: 20
                    weight: Font.DemiBold
                }
                PText {
                    anchors.verticalCenter: parent.verticalCenter
                    tokens: desk.tokens
                    text: i18n("routine today")
                    size: 13.5
                    color: desk.tokens.fg2
                }
                PText {
                    anchors.verticalCenter: parent.verticalCenter
                    visible: desk.weekMissed > 0
                    tokens: desk.tokens
                    text: "· " + i18np("%1 missed this week", "%1 missed this week", desk.weekMissed)
                    size: 13.5
                    color: desk.tokens.warn
                }
            }
            HButton {
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                anchors.verticalCenterOffset: 4
                visible: desk.routine && desk.routine.missed > 0
                height: 30
                tokens: desk.tokens
                kind: "accent"
                text: i18n("Catch up")
                onClicked: if (desk.actions) desk.actions.catchUp()
            }
        }

        // The next three days.
        Column {
            width: parent.width
            topPadding: 18
            spacing: 16

            Repeater {
                model: desk.days

                Column {
                    id: dayCol
                    required property var modelData
                    required property int index
                    readonly property date date: Util.parseDate(modelData.date) || new Date()
                    readonly property string title: index === 0 && modelData.short
                                                    ? modelData.label + " · " + modelData.short
                                                    : modelData.label + (modelData.date ? " " + date.getDate() : "")
                    width: parent.width
                    spacing: 6

                    Item {
                        width: parent.width
                        height: 28
                        PText {
                            anchors.baseline: parent.bottom
                            anchors.baselineOffset: -8
                            width: parent.width - loadLabel.implicitWidth - 12
                            tokens: desk.tokens
                            text: dayCol.title
                            size: 16
                            font.weight: Font.DemiBold
                        }
                        PText {
                            id: loadLabel
                            anchors.right: parent.right
                            anchors.baseline: parent.bottom
                            anchors.baselineOffset: -8
                            tokens: desk.tokens
                            text: dayCol.modelData.load_label || ""
                            size: 12.5
                            color: desk.tokens.fg3
                        }
                        Rectangle {
                            anchors.bottom: parent.bottom
                            width: parent.width
                            height: 1
                            color: desk.tokens.line
                        }
                    }

                    Column {
                        width: parent.width
                        spacing: 3
                        Repeater {
                            model: (dayCol.modelData.items || []).slice(0, 6)
                            AheadItem {
                                required property var modelData
                                width: parent.width
                                tokens: desk.tokens
                                item: modelData
                            }
                        }
                    }
                }
            }
        }

        // Someday pick on light days.
        Item {
            visible: desk.lightAhead && desk.ahead && desk.ahead.someday_pick
            width: parent.width
            height: visible ? 46 : 0

            Rectangle {
                y: 16
                width: parent.width
                height: 1
                color: desk.tokens.line
            }
            Row {
                y: 28
                spacing: 10
                width: parent.width
                Icon {
                    anchors.verticalCenter: parent.verticalCenter
                    path: Icons.star
                    size: 16
                    color: desk.tokens.fg2
                }
                PText {
                    anchors.verticalCenter: parent.verticalCenter
                    width: parent.width - 26
                    tokens: desk.tokens
                    text: desk.ahead && desk.ahead.someday_pick
                          ? i18n("A light day ahead: maybe %1 from Someday", desk.ahead.someday_pick.title) : ""
                    size: 13.5
                    color: desk.tokens.fg2
                }
            }
        }
    }
}
