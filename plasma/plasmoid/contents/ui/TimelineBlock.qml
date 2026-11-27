pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Shapes

// One timeline block. Events and tasks are filled with their calendar colour
// and outlined in ink; suggested slots are dashed accent; busy is a quiet track.
Item {
    id: block

    property var tokens
    property var entry
    property bool past: false
    property bool showJoin: false

    signal joinClicked()

    readonly property string kind: entry ? entry.kind : "event"
    readonly property bool suggested: kind === "suggested"
    readonly property bool busy: kind === "busy"
    readonly property bool compact: height < 34
    readonly property color fill: {
        if (suggested)
            return tokens.accentSoft
        if (busy)
            return tokens.track
        if (kind === "task")
            return tokens.calTask
        return entry && entry.color ? entry.color : tokens.calWork
    }
    readonly property color titleColor: suggested ? tokens.accent : (busy ? tokens.fg3 : tokens.blockInk)
    readonly property color timeColor: suggested ? tokens.accent : (busy ? tokens.fg3 : tokens.blockInk2)

    objectName: "timelineBlock"
    opacity: past ? 0.5 : 1
    Accessible.role: Accessible.ListItem
    Accessible.name: (suggested ? i18n("Suggested: %1", entry.title) : entry.title) + ", " + entry.start + "–" + entry.end

    Rectangle {
        anchors.fill: parent
        radius: 8
        color: block.fill
        border.width: block.suggested ? 0 : 1.5
        border.color: block.busy ? block.tokens.line : block.tokens.ink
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

        Column {
            visible: !block.compact
            y: 5
            width: parent.width
            spacing: 0

            PText {
                tokens: block.tokens
                width: parent.width
                text: block.entry.title
                size: 13.5
                font.weight: Font.DemiBold
                color: block.titleColor
            }
            Num {
                tokens: block.tokens
                text: block.entry.start + " – " + block.entry.end
                size: 12
                color: block.timeColor
            }
        }

        Row {
            visible: block.compact
            anchors.verticalCenter: parent.verticalCenter
            width: parent.width
            spacing: 8

            PText {
                id: compactTitle
                tokens: block.tokens
                width: Math.min(implicitWidth, parent.width - (compactTime.visible ? compactTime.implicitWidth + 8 : 0))
                text: block.entry.title
                size: 12.5
                font.weight: Font.DemiBold
                color: block.titleColor
            }
            Num {
                id: compactTime
                visible: block.width > 150
                tokens: block.tokens
                text: block.entry.start
                size: 11.5
                color: block.timeColor
            }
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
        height: Math.min(26, block.height - 4)
        tokens: block.tokens
        kind: "filled"
        text: i18n("Join")
        size: 12
        Accessible.name: i18n("Join %1", block.entry.title)
        onClicked: block.joinClicked()

        background: Rectangle {
            radius: height / 2
            color: joinButton.hovered ? "#2d1a10" : block.tokens.blockInk
        }
        contentItem: PText {
            tokens: block.tokens
            text: joinButton.text
            size: 12
            font.weight: Font.DemiBold
            color: "#f2eadb"
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
        }
    }
}
