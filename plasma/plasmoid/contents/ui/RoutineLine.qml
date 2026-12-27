pragma ComponentBehavior: Bound

import QtQuick

// "3/9 routine · 1 missed" and the Catch up button, shared by the popup and
// the desktop card. The missed text gives way before the button does.
Item {
    id: line

    property var tokens
    property var routine
    property string label
    property string missedText
    property int missed: 0
    property real size: 13.5
    property bool ruled: false
    property var actions
    property bool busy: false

    signal failed(string text)

    implicitHeight: Math.max(catchUp.implicitHeight, count.implicitHeight) + (ruled ? 9 : 0)

    Rectangle {
        visible: line.ruled
        width: parent.width
        height: 1
        color: line.tokens.line
    }

    Num {
        id: count
        anchors.verticalCenter: catchUp.verticalCenter
        tokens: line.tokens
        text: line.routine ? line.routine.done + "/" + line.routine.total : ""
        size: line.size + 5
        weight: Font.DemiBold
    }
    PText {
        id: what
        anchors.left: count.right
        anchors.leftMargin: 8
        anchors.baseline: count.baseline
        tokens: line.tokens
        text: line.label
        size: line.size
        color: line.tokens.fg2
    }
    PText {
        anchors.left: what.right
        anchors.leftMargin: 5
        anchors.right: catchUp.visible ? catchUp.left : parent.right
        anchors.rightMargin: 8
        anchors.baseline: count.baseline
        visible: line.missed > 0
        tokens: line.tokens
        text: "· " + line.missedText
        size: line.size
        color: line.tokens.warn
    }
    HButton {
        id: catchUp
        objectName: "catchUp"
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        // Kept in the layout when hidden, so the line doesn't change height.
        visible: line.routine !== null && line.routine !== undefined && line.routine.missed > 0
        enabled: !line.busy
        tokens: line.tokens
        kind: "accent"
        text: i18n("Catch up")
        Accessible.description: i18n("Move missed routine steps to their next time")
        onClicked: {
            if (!line.actions)
                return
            line.busy = true
            line.actions.catchUp((moved, answered) => {
                line.busy = false
                if (answered === false)
                    line.failed(i18n("Thyme didn't answer, so your routine may not have changed."))
                else if (!(Number(moved) > 0))
                    line.failed(i18n("No routine steps could be moved."))
            })
        }
    }
}
