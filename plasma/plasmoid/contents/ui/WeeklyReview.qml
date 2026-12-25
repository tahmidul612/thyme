pragma ComponentBehavior: Bound

import QtQuick

// The weekly-review card, on the desktop card's review day: four counts for the
// week and one line about the next.
Rectangle {
    id: card

    property var tokens
    property var review: null // AheadView.review
    property OverdueMover mover

    readonly property int done: review ? review.done : 0
    readonly property int missed: review ? review.missed : 0
    readonly property int triage: review ? review.triage : 0
    readonly property int unscheduled: review ? review.unscheduled : 0
    // The routine counts miss the days Thyme didn't sync.
    readonly property string gap: review && review.incomplete ? i18n("Done and missed: %1 of 7 days logged", review.logged_days) : ""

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
    Accessible.name: i18n("Weekly review: %1 done, %2 missed, %3 to triage, %4 unscheduled", done, missed, triage, unscheduled) + (gap ? ". " + gap : "")

    Column {
        id: body
        x: 16
        y: 14
        width: parent.width - 32
        spacing: 7

        Item {
            width: parent.width
            height: title.implicitHeight

            PText {
                id: title
                tokens: card.tokens
                text: i18n("Weekly review")
                size: 15
                font.weight: Font.DemiBold
                Accessible.role: Accessible.Heading
            }
            PText {
                anchors.right: parent.right
                anchors.baseline: title.baseline
                width: Math.min(implicitWidth, parent.width - title.implicitWidth - 12)
                tokens: card.tokens
                text: card.review ? card.review.range_label : ""
                size: 12
                color: card.tokens.fg3
            }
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
            tokens: card.tokens
            text: card.gap
            size: 12
            color: card.tokens.fg2
        }
        PText {
            visible: text !== ""
            width: parent.width
            wrapMode: Text.Wrap
            maximumLineCount: 2
            tokens: card.tokens
            text: card.review ? card.review.note : ""
            size: 13
            color: card.tokens.fg2
        }
        PText {
            visible: text !== ""
            width: parent.width
            wrapMode: Text.Wrap
            tokens: card.tokens
            text: card.mover.explanation
            size: 12
            color: card.tokens.fg2
        }
        MoveOverdueButton {
            tokens: card.tokens
            mover: card.mover
            kind: "accent"
        }
    }
}
