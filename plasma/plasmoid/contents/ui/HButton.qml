pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Templates as T

// Hearth button. kind: "chip" (outlined pill), "accent" (accent outline),
// "filled" (accent fill), "warn" (warn outline), "ghost" (icon only).
T.AbstractButton {
    id: button

    property var tokens
    property string kind: "chip"
    property var iconPath: "" // see Icon.path
    property real size: 12.5
    property string tip: ""
    property color ringColor: tokens ? tokens.accentText : "orange"
    readonly property real unit: tokens ? tokens.s : 1

    readonly property color tone: {
        if (!tokens)
            return "#d1c6b3"
        if (kind === "filled")
            return tokens.accentInk
        if (kind === "accent")
            return tokens.accentText
        if (kind === "warn")
            return tokens.warn
        if (kind === "ghost")
            return hovered || visualFocus ? tokens.accentText : tokens.fg3
        return hovered || visualFocus ? tokens.accentText : tokens.fg2
    }

    implicitHeight: Math.round(28 * unit)
    implicitWidth: kind === "ghost" ? implicitHeight : row.implicitWidth + 22
    hoverEnabled: true
    focusPolicy: Qt.TabFocus
    Accessible.role: Accessible.Button
    Accessible.name: text || tip
    Accessible.onPressAction: click()

    // Space comes with the template; Enter depends on the platform theme.
    Keys.onReturnPressed: event => { if (!event.isAutoRepeat) click() }
    Keys.onEnterPressed: event => { if (!event.isAutoRepeat) click() }

    // Icon-only buttons say what they do on hover and on keyboard focus.
    QQC2.ToolTip.text: tip
    QQC2.ToolTip.delay: 600
    QQC2.ToolTip.visible: tip !== "" && text === "" && (hovered || visualFocus)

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
    }

    // Outside `background`, so a button with its own background keeps the ring.
    FocusRing {
        shown: button.visualFocus
        radius: (button.kind === "ghost" ? 8 : button.height / 2) + 3
        ringColor: button.ringColor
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
                size: (button.kind === "ghost" ? 16 : 13) * button.unit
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
