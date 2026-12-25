pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Templates as T

import "Icons.js" as Icons

// The 22 px completion ring: fills with the accent and draws the check (quick).
T.AbstractButton {
    id: check

    property var tokens

    implicitWidth: Math.round(22 * tokens.s)
    implicitHeight: implicitWidth
    hoverEnabled: true
    focusPolicy: Qt.TabFocus
    Accessible.role: Accessible.CheckBox
    Accessible.checkable: true
    Accessible.checked: checked
    Accessible.onPressAction: click()
    Accessible.onToggleAction: click()
    Keys.onReturnPressed: event => { if (!event.isAutoRepeat) click() }
    Keys.onEnterPressed: event => { if (!event.isAutoRepeat) click() }

    FocusRing {
        shown: check.visualFocus
        radius: height / 2
        ringColor: check.tokens.accentText
    }

    background: Rectangle {
        radius: height / 2
        color: check.checked ? check.tokens.accent : "transparent"
        border.width: 1.5
        border.color: check.checked || check.hovered || check.visualFocus ? check.tokens.accent : check.tokens.fg3

        Behavior on color {
            ColorAnimation { duration: check.tokens.quick }
        }
    }

    contentItem: Item {
        Icon {
            anchors.centerIn: parent
            path: Icons.check
            size: 12 * check.tokens.s
            strokeWidth: 3.2
            color: check.tokens.accentInk
            opacity: check.checked ? 1 : 0
            scale: check.checked ? 1 : 0.6

            Behavior on opacity {
                NumberAnimation { duration: check.tokens.quick; easing.type: Easing.OutQuint }
            }
            Behavior on scale {
                NumberAnimation { duration: check.tokens.standard; easing.type: Easing.OutQuint }
            }
        }
    }
}
