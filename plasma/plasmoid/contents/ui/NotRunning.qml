pragma ComponentBehavior: Bound

import QtQuick

import "Ids.js" as Ids

// Shown when thymed isn't on the bus: calm, with the command to start it.
Column {
    id: notRunning

    property var tokens

    objectName: "notRunning"
    spacing: 10
    Accessible.role: Accessible.StaticText
    Accessible.name: i18n("Thyme isn't running. Start it with %1", Ids.START_COMMAND)

    PText {
        tokens: notRunning.tokens
        text: i18n("Thyme isn't running")
        size: 20
        font.weight: Font.DemiBold
    }
    PText {
        width: parent.width
        wrapMode: Text.Wrap
        tokens: notRunning.tokens
        text: i18n("The clock keeps time; your day appears once the Thyme service starts. Start it with:")
        size: 14
        color: notRunning.tokens.fg2
    }
    CommandChip {
        text: Ids.START_COMMAND
    }
    PText {
        width: parent.width
        wrapMode: Text.Wrap
        tokens: notRunning.tokens
        text: i18n("To try it with sample data instead:")
        size: 13
        color: notRunning.tokens.fg3
    }
    CommandChip {
        text: "thymed --demo"
    }

    component CommandChip: Rectangle {
        property alias text: cmd.text
        width: cmd.implicitWidth + 24
        height: cmd.implicitHeight + 14
        radius: 8
        color: notRunning.tokens.chip
        border.width: 1
        border.color: notRunning.tokens.line

        TextEdit {
            id: cmd
            anchors.centerIn: parent
            readOnly: true
            selectByMouse: true
            textFormat: TextEdit.PlainText
            font.family: "monospace"
            font.pixelSize: Math.round(13 * notRunning.tokens.s)
            color: notRunning.tokens.fg
            selectionColor: notRunning.tokens.accent
            selectedTextColor: notRunning.tokens.accentInk
        }
    }
}
