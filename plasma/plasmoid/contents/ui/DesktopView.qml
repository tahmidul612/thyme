pragma ComponentBehavior: Bound

import QtQuick

import "Icons.js" as Icons
import "Phrases.js" as Phrases
import "Util.js" as Util

// The desktop widget: the pinned card with Ahead and the week.
Card {
    id: desk

    property var day
    property var ahead
    property date now: new Date()
    property var actions
    property bool running: true
    property string problem: "" // AgendaClient.problem
    readonly property var review: ahead && ahead.review ? ahead.review : null // the review day only
    readonly property bool hasView: running && !!ahead
    readonly property var sync: day ? day.sync : null
    readonly property bool stale: !!sync && ["offline", "stale", "silent"].indexOf(sync.state) >= 0
    readonly property real unit: tokens ? tokens.s : 1

    readonly property var next: day ? day.next : null
    readonly property real inMin: Util.nextIn(next, day, now)
    readonly property var routine: day && day.routine ? day.routine : null
    readonly property var days: ahead && ahead.days ? ahead.days.slice(0, 3) : []
    readonly property bool lightAhead: days.some(d => d.load_pct < 40)
    readonly property int weekMissed: (ahead && ahead.week ? ahead.week : []).reduce((n, w) => n + (w.missed || 0), 0)

    implicitWidth: Math.round(500 * unit)
    implicitHeight: (hasView ? deskBody.implicitHeight : idle.implicitHeight) + padTop + padBottom
    padTop: 28
    padBottom: 20

    OverdueMover {
        id: overdueMover
        actions: desk.actions
        overdue: Util.overdueCount(desk.day)
        // Today is the fresher of the two when both are there.
        movable: desk.day ? desk.day.overdue_movable || 0 : (desk.review ? desk.review.overdue_movable || 0 : 0)
        onFinished: (text, complete) => notice.show(text, complete)
    }

    NotRunning {
        id: idle
        visible: !desk.hasView
        mode: !desk.running ? "stopped" : (desk.problem || "waiting")
        width: parent.width
        tokens: desk.tokens
    }

    Column {
        id: deskBody
        visible: desk.hasView
        width: parent.width
        spacing: 0

        // Heading and the next event.
        Item {
            width: parent.width
            height: Math.max(22, heading.implicitHeight)

            PText {
                id: heading
                anchors.bottom: parent.bottom
                tokens: desk.tokens
                text: (desk.review ? i18n("This week · and ahead") : i18n("Ahead")).toUpperCase()
                size: 13
                font.weight: Font.DemiBold
                font.letterSpacing: 13 * 0.12
                color: desk.tokens.fg3
                Accessible.role: Accessible.Heading
            }
            Item {
                id: nextLine
                anchors.left: heading.right
                anchors.leftMargin: 24
                anchors.right: parent.right
                anchors.baseline: heading.baseline
                visible: desk.next !== null && desk.next !== undefined
                Accessible.role: Accessible.StaticText
                Accessible.name: desk.next ? i18n("Next: %1 %2", desk.next.title, nextTime.text) : ""

                Num {
                    id: nextTime
                    anchors.right: parent.right
                    anchors.baseline: parent.top
                    tokens: desk.tokens
                    // A next event on another day shows its day and time, never "now".
                    text: desk.next && desk.next.day_label ? Util.nextWhen(desk.next) : Phrases.until(desk.inMin)
                    size: 13.5
                    color: desk.tokens.accentText
                }
                PText {
                    id: nextTitle
                    anchors.right: nextTime.left
                    anchors.rightMargin: 5
                    anchors.baseline: parent.top
                    width: Math.min(implicitWidth, parent.width - nextTime.implicitWidth - nextLabel.implicitWidth - 10)
                    tokens: desk.tokens
                    text: desk.next ? desk.next.title : ""
                    size: 13.5
                    font.weight: Font.DemiBold
                }
                PText {
                    id: nextLabel
                    anchors.right: nextTitle.left
                    anchors.rightMargin: 5
                    anchors.baseline: parent.top
                    tokens: desk.tokens
                    text: i18n("Next:")
                    size: 13.5
                    color: desk.tokens.fg2
                }
            }
        }

        // Stale data, account trouble and failed actions, each only when present.
        Item {
            visible: chip.shown
            width: parent.width
            height: chip.implicitHeight + 12
            SyncChip {
                id: chip
                y: 12
                width: Math.min(implicitWidth, parent.width)
                tokens: desk.tokens
                sync: desk.sync
            }
        }
        Item {
            visible: attention.hasAny
            width: parent.width
            height: attention.implicitHeight + 12
            StatusBanners {
                id: attention
                y: 12
                width: parent.width
                attentionOnly: true
                tokens: desk.tokens
                day: desk.day
            }
        }
        Item {
            visible: notice.visible
            width: parent.width
            height: notice.implicitHeight + 12
            Notice {
                id: notice
                y: 12
                width: parent.width
                height: implicitHeight
                tokens: desk.tokens
            }
        }

        WeekStrip {
            width: parent.width
            topPadding: 16
            tokens: desk.tokens
            week: desk.ahead && desk.ahead.week ? desk.ahead.week : []
            aheadDays: desk.ahead && desk.ahead.days ? desk.ahead.days : []
            stale: desk.stale
        }

        // Routine today and Catch up.
        Item {
            visible: desk.routine !== null && desk.routine.total > 0
            width: parent.width
            height: routineLine.implicitHeight + 16
            RoutineLine {
                id: routineLine
                y: 12
                width: parent.width
                tokens: desk.tokens
                routine: desk.routine
                label: i18n("routine today")
                missedText: i18np("%1 missed this week", "%1 missed this week", desk.weekMissed)
                missed: desk.weekMissed
                actions: desk.actions
                onFailed: text => notice.show(text)
            }
        }

        // The weekly review, on its day.
        Item {
            visible: desk.review !== null
            width: parent.width
            height: reviewCard.implicitHeight + 16
            WeeklyReview {
                id: reviewCard
                y: 16
                width: parent.width
                height: implicitHeight
                tokens: desk.tokens
                review: desk.review
                mover: overdueMover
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
                        height: Math.round(28 * desk.unit)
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

                    PText {
                        visible: dayCol.modelData.items.length === 0
                        tokens: desk.tokens
                        text: i18n("Nothing planned")
                        size: 14
                        color: desk.tokens.fg3
                    }
                    Column {
                        visible: dayCol.modelData.items.length > 0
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
            visible: desk.lightAhead && !!desk.ahead && !!desk.ahead.someday_pick
            width: parent.width
            height: visible ? someday.implicitHeight + 28 : 0

            Rectangle {
                y: 16
                width: parent.width
                height: 1
                color: desk.tokens.line
            }
            Row {
                id: someday
                y: 28
                spacing: 10
                width: parent.width
                Icon {
                    anchors.verticalCenter: parent.verticalCenter
                    path: Icons.star
                    size: 16 * desk.unit
                    color: desk.tokens.fg2
                }
                PText {
                    anchors.verticalCenter: parent.verticalCenter
                    width: parent.width - 16 * desk.unit - 10
                    wrapMode: Text.Wrap
                    maximumLineCount: 2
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
