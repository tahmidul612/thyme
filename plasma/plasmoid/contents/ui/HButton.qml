pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Templates as T

// Hearth button. kind: "chip" (outlined pill), "accent" (accent outline),
// "filled" (accent fill), "warn" (warn outline), "ghost" (icon only).
T.AbstractButton {
    id: button

    property var tokens
    property string kind: "chip"
    property string iconPath: ""
    property real size: 12.5
    property string tip: ""

    readonly property color tone: {
        if (!tokens)
            return "#d1c6b3"
        if (kind === "filled")
            return tokens.accentInk
        if (kind === "accent")
            return tokens.accent
        if (kind === "warn")
            return tokens.warn
        if (kind === "ghost")
            return hovered || visualFocus ? tokens.accent : tokens.fg3
        return hovered || visualFocus ? tokens.accent : tokens.fg2
    }

    implicitHeight: kind === "ghost" ? 28 : 28
    implicitWidth: kind === "ghost" ? 28 : row.implicitWidth + 22
    hoverEnabled: true
    focusPolicy: Qt.TabFocus
    Accessible.role: Accessible.Button
    Accessible.name: text || tip

    background: Rectangle {
        radius: button.kind === "ghost" ? 8 : height / 2
        color: {
            if (!button.tokens)
                return "transparent"
            if (button.kind === "filled")
                return button.tokens.accent
            if (button.kind === "ghost")
                return button.hovered || button.pressed ? button.tokens.chip : "transparent"
            return button.pressed ? button.tokens.chip : "transparent"
        }
        border.width: button.kind === "ghost" || button.kind === "filled" ? 0 : 1.5
        border.color: {
            if (!button.tokens)
                return "transparent"
            if (button.kind === "accent")
                return button.tokens.accent
            if (button.kind === "warn")
                return button.tokens.warn
            return button.hovered || button.visualFocus ? button.tokens.accent : button.tokens.line
        }

        Rectangle {
            anchors.fill: parent
            anchors.margins: -3
            radius: parent.radius + 3
            color: "transparent"
            border.width: 2
            border.color: button.tokens ? button.tokens.accent : "orange"
            visible: button.visualFocus
        }
    }

    contentItem: Item {
        implicitWidth: row.implicitWidth
        implicitHeight: row.implicitHeight

        Row {
            id: row
            anchors.centerIn: parent
            spacing: 6

            Icon {
                anchors.verticalCenter: parent.verticalCenter
                visible: button.iconPath !== ""
                path: button.iconPath
                color: button.tone
                size: button.kind === "ghost" ? 16 : 13
            }
            PText {
                anchors.verticalCenter: parent.verticalCenter
                visible: button.text !== ""
                tokens: button.tokens
                text: button.text
                size: button.size
                color: button.tone
                font.weight: button.kind === "chip" ? Font.Normal : Font.DemiBold
            }
        }
    }
}
