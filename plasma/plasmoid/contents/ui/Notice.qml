pragma ComponentBehavior: Bound

import QtQuick

import "Icons.js" as Icons

// One line saying that an action failed. It leaves after 12 s or on Dismiss;
// the timer waits while the pointer or the keyboard focus is on it.
Rectangle {
    id: notice

    property var tokens
    property string text: ""

    function show(message) {
        text = message
        leave.restart()
    }

    objectName: "notice"
    visible: text !== ""
    implicitHeight: visible ? Math.max(label.implicitHeight, dismiss.implicitHeight) + 14 : 0
    radius: 10
    color: tokens.warnSoft
    border.width: 1
    border.color: tokens.warn
    Accessible.role: Accessible.AlertMessage
    Accessible.name: text

    Icon {
        id: icon
        x: 12
        anchors.verticalCenter: parent.verticalCenter
        path: Icons.alert
        size: 18 * notice.tokens.s
        strokeWidth: 2.2
        color: notice.tokens.warn
    }
    PText {
        id: label
        anchors.left: icon.right
        anchors.leftMargin: 10
        anchors.right: dismiss.left
        anchors.rightMargin: 8
        anchors.verticalCenter: parent.verticalCenter
        wrapMode: Text.Wrap
        tokens: notice.tokens
        text: notice.text
        size: 13.5
    }
    HButton {
        id: dismiss
        objectName: "dismissNotice"
        anchors.right: parent.right
        anchors.rightMargin: 6
        anchors.verticalCenter: parent.verticalCenter
        tokens: notice.tokens
        kind: "ghost"
        iconPath: Icons.close
        tip: i18n("Dismiss")
        onClicked: notice.text = ""
    }
    HoverHandler { id: hover }
    Timer {
        id: leave
        interval: 12000
        running: notice.visible && !hover.hovered && !dismiss.activeFocus
        onTriggered: notice.text = ""
    }
}
