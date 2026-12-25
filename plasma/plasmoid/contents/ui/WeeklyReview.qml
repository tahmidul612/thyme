pragma ComponentBehavior: Bound

import QtQuick

// The weekly-review card, on the desktop card's review day: four counts for the
// week and one line about the next.
Rectangle {
    id: card

    property var tokens
    property int done: 0
    property int missed: 0
    property int triage: 0
    property int unscheduled: 0
    property string note: ""

    readonly property var counts: [
        { n: done, label: i18n("done"), warn: false },
        { n: missed, label: i18n("missed"), warn: missed > 0 },
        { n: triage, label: i18n("to triage"), warn: false },
        { n: unscheduled, label: i18n("unscheduled"), warn: false }
    ]

    objectName: "weeklyReview"
    implicitHeight: body.implicitHeight + 28
    radius: 12
    color: tokens.accentSoft
    border.width: 1.5
    border.color: tokens.accent
    Accessible.role: Accessible.Grouping
    Accessible.name: i18n("Weekly review: %1 done, %2 missed, %3 to triage, %4 unscheduled", done, missed, triage, unscheduled)

    Column {
        id: body
        x: 16
        y: 14
        width: parent.width - 32
        spacing: 7

        PText {
            tokens: card.tokens
            text: i18n("Weekly review")
            size: 15
            font.weight: Font.DemiBold
            Accessible.role: Accessible.Heading
        }
        Row {
            width: parent.width

            Repeater {
                model: card.counts

                Column {
                    id: cell
                    required property var modelData
                    width: body.width / card.counts.length

                    Num {
                        anchors.horizontalCenter: parent.horizontalCenter
                        tokens: card.tokens
                        text: cell.modelData.n
                        size: 22
                        opticalSize: 22
                        weight: Font.DemiBold
                        color: cell.modelData.warn ? card.tokens.warn : card.tokens.fg
                    }
                    PText {
                        width: parent.width - 4
                        anchors.horizontalCenter: parent.horizontalCenter
                        horizontalAlignment: Text.AlignHCenter
                        fontSizeMode: Text.HorizontalFit
                        minimumPixelSize: 9
                        tokens: card.tokens
                        text: cell.modelData.label
                        size: 11.5
                        color: card.tokens.fg3
                    }
                }
            }
        }
        PText {
            visible: text !== ""
            width: parent.width
            wrapMode: Text.Wrap
            maximumLineCount: 2
            tokens: card.tokens
            text: card.note
            size: 13
            color: card.tokens.fg2
        }
    }
}
