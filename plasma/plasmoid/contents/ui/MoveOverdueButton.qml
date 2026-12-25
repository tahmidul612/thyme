pragma ComponentBehavior: Bound

import QtQuick

import "Icons.js" as Icons

// The button for OverdueMover: ask, confirm on a second press, then progress.
Row {
    id: move

    property var tokens
    property OverdueMover mover
    property string kind: "warn"

    objectName: "moveOverdue"
    visible: mover.offered
    spacing: 4

    Keys.onEscapePressed: event => {
        event.accepted = mover.phase === "confirm"
        mover.cancel()
    }

    Icon {
        anchors.verticalCenter: parent.verticalCenter
        visible: move.mover.busy
        path: Icons.refresh
        size: 14 * move.tokens.s
        color: move.tokens.fg2
        RotationAnimation on rotation {
            running: move.mover.busy && move.visible && move.tokens.breathe > 0
            loops: Animation.Infinite
            from: 0
            to: 360
            duration: 1600
        }
    }
    PText {
        objectName: "moveProgress"
        anchors.verticalCenter: parent.verticalCenter
        visible: move.mover.busy
        tokens: move.tokens
        text: move.mover.busy ? move.mover.label : ""
        size: 12.5
        color: move.tokens.fg2
        Accessible.role: Accessible.AlertMessage
    }
    HButton {
        objectName: "movePress"
        visible: !move.mover.busy
        tokens: move.tokens
        kind: move.mover.phase === "confirm" ? "filled" : move.kind
        text: move.mover.label
        Accessible.description: move.mover.explanation
        onClicked: move.mover.press()
    }
    HButton {
        objectName: "moveCancel"
        visible: move.mover.phase === "confirm"
        tokens: move.tokens
        kind: "chip"
        text: i18n("Cancel")
        onClicked: move.mover.cancel()
    }
}
