pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Shapes

import "Util.js" as Util

// One timeline block. Events and tasks are filled with their calendar colour
// and outlined in ink; suggested slots are dashed accent; busy is a quiet track.
Item {
    id: block

    property var tokens
    property var entry
    property bool past: false
    property bool stale: false
    property bool showJoin: false

    signal joinClicked()

    readonly property string kind: entry ? entry.kind : "event"
    readonly property bool suggested: kind === "suggested"
    readonly property bool busy: kind === "busy"
    // Two lines only when both fit; otherwise title and start share one.
    readonly property bool compact: height < fullTitle.implicitHeight + fullTime.implicitHeight + 6
    // An opaque fill, so the ink can be chosen for contrast. Past blocks fade
    // their fill, never their text.
    readonly property string base: {
        const c = kind === "task" ? tokens.calTask : (entry && entry.color ? entry.color : tokens.calWork)
        return stale ? Util.faded(c) : c
    }
    readonly property string fill: past ? Util.mix(base, tokens.surface, 0.35) : base
    readonly property color textColor: suggested ? tokens.accentText : (busy ? tokens.fg3 : (past ? tokens.fg : Util.inkOn(fill)))
    readonly property string timeRange: (entry.start || "") + " – "
                                        + (entry.end_day_label ? entry.end_day_label + (entry.end !== "24:00" ? " " + entry.end : "") : (entry.end || ""))

    objectName: "timelineBlock"
    Accessible.role: Accessible.ListItem
    Accessible.name: (suggested ? i18n("Suggested: %1", entry.title) : entry.title) + ", " + timeRange + (past ? ", " + i18n("past") : "")

    Rectangle {
        anchors.fill: parent
        radius: 8
        color: block.suggested ? block.tokens.accentSoft : (block.busy ? block.tokens.track : block.fill)
        border.width: block.suggested ? 0 : 1.5
        border.color: block.busy ? block.tokens.line : (block.past ? Util.mix(block.tokens.ink, block.tokens.surface, 0.4) : block.tokens.ink)
    }

    Shape {
        anchors.fill: parent
        visible: block.suggested
        preferredRendererType: Shape.CurveRenderer

        ShapePath {
            strokeColor: block.tokens.accent
            strokeWidth: 1.5
            strokeStyle: ShapePath.DashLine
            dashPattern: [3, 2.5]
            fillColor: "transparent"
            PathRectangle {
                x: 0.75
                y: 0.75
                width: block.width - 1.5
                height: block.height - 1.5
                radius: 8
            }
        }
    }

    Item {
        anchors.fill: parent
        anchors.leftMargin: 10
        anchors.rightMargin: joinButton.visible ? joinButton.width + 14 : 8
        clip: false

        PText {
            id: fullTitle
            visible: !block.compact
            y: Math.min(5, (parent.height - height - fullTime.height) / 2)
            tokens: block.tokens
            width: parent.width
            text: block.entry.title
            size: 13.5
            font.weight: Font.DemiBold
            color: block.textColor
        }
        Num {
            id: fullTime
            visible: !block.compact
            anchors.top: fullTitle.bottom
            tokens: block.tokens
            width: parent.width
            elide: Text.ElideRight
            text: block.timeRange
            size: 12
            color: block.textColor
        }

        PText {
            id: compactTitle
            visible: block.compact
            anchors.verticalCenter: parent.verticalCenter
            tokens: block.tokens
            width: Math.min(implicitWidth, parent.width - (compactTime.visible ? compactTime.implicitWidth + 8 : 0))
            text: block.entry.title
            // Never taller than the block, whatever the system font size.
            size: Math.min(12.5, block.height * 0.7 / block.tokens.s)
            font.weight: Font.DemiBold
            color: block.textColor
        }
        Num {
            id: compactTime
            visible: block.compact && block.width > 150 * block.tokens.s
            anchors.left: compactTitle.right
            anchors.leftMargin: 8
            anchors.baseline: compactTitle.baseline
            tokens: block.tokens
            text: block.entry.start
            size: compactTitle.size - 1
            color: block.textColor
        }
    }

    HButton {
        id: joinButton
        objectName: "join"
        visible: block.showJoin
        anchors.right: parent.right
        anchors.rightMargin: 8
        anchors.top: parent.top
        anchors.topMargin: block.compact ? (parent.height - height) / 2 : 6
        height: Math.min(26 * block.tokens.s, block.height - 4)
        ringColor: block.textColor
        tokens: block.tokens
        kind: "filled"
        text: i18n("Join")
        size: 12
        Accessible.name: i18n("Join %1", block.entry.title)
        onClicked: block.joinClicked()

        background: Rectangle {
            radius: height / 2
            color: block.textColor
            opacity: joinButton.hovered ? 0.85 : 1
        }
        contentItem: PText {
            tokens: block.tokens
            text: joinButton.text
            size: 12
            font.weight: Font.DemiBold
            color: Util.inkOn(String(block.textColor))
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
        }
    }
}
