pragma ComponentBehavior: Bound

import QtQuick

import "Ids.js" as Ids

// Shown instead of the day when there is none to show: thymed isn't on the bus
// ("stopped"), hasn't answered yet ("waiting"), doesn't answer ("silent"), or
// sent something that isn't a day ("unreadable"). Calm, with the next step.
Column {
    id: notRunning

    property var tokens
    property string mode: "stopped"
    property bool illustrated: false // the popup has room for a drawing

    readonly property string title: {
        switch (mode) {
        case "waiting": return i18n("Getting your day…")
        case "silent": return i18n("Thyme isn't answering")
        case "unreadable": return i18n("Thyme and this widget don't match")
        default: return i18n("Thyme isn't running")
        }
    }
    readonly property string detail: {
        switch (mode) {
        case "waiting": return ""
        case "silent": return i18n("The widget keeps trying. If this lasts, restart the service with:")
        case "unreadable": return i18n("The service sent a day this widget can't read. Update both, then restart the service with:")
        default: return i18n("The clock keeps time; your day appears once the Thyme service starts. Start it with:")
        }
    }
    readonly property string command: mode === "waiting" ? "" : (mode === "stopped" ? Ids.START_COMMAND : Ids.START_COMMAND.replace(" start ", " restart "))

    objectName: "notRunning"
    spacing: 10

    Illustration {
        objectName: "illustration"
        tokens: notRunning.tokens
        name: !notRunning.illustrated || notRunning.mode === "waiting" ? ""
              : (notRunning.mode === "stopped" ? "getting-started" : "offline")
    }
    PText {
        width: parent.width
        wrapMode: Text.Wrap
        tokens: notRunning.tokens
        text: notRunning.title
        size: 20
        font.weight: Font.DemiBold
        Accessible.role: Accessible.Heading
    }
    PText {
        visible: text !== ""
        width: parent.width
        wrapMode: Text.Wrap
        maximumLineCount: 6
        tokens: notRunning.tokens
        text: notRunning.detail
        size: 14
        color: notRunning.tokens.fg2
    }
    CommandChip {
        visible: text !== ""
        text: notRunning.command
    }
    PText {
        visible: notRunning.mode === "stopped"
        width: parent.width
        wrapMode: Text.Wrap
        tokens: notRunning.tokens
        text: i18n("To try it with sample data instead:")
        size: 13
        color: notRunning.tokens.fg3
    }
    CommandChip {
        visible: notRunning.mode === "stopped"
        text: "thymed --demo"
    }

    component CommandChip: Rectangle {
        property alias text: cmd.text
        width: cmd.implicitWidth + 24
        height: cmd.implicitHeight + 14
        radius: 8
        color: notRunning.tokens.chip
        border.width: 1
        border.color: cmd.activeFocus ? notRunning.tokens.accentText : notRunning.tokens.line

        TextEdit {
            id: cmd
            anchors.centerIn: parent
            readOnly: true
            selectByMouse: true
            // Reachable by keyboard, so the command can be copied without a mouse.
            activeFocusOnTab: true
            onActiveFocusChanged: activeFocus ? selectAll() : deselect()
            Accessible.role: Accessible.StaticText
            Accessible.name: text
            textFormat: TextEdit.PlainText
            font.family: "monospace"
            font.pixelSize: Math.round(13 * notRunning.tokens.s)
            color: notRunning.tokens.fg
            selectionColor: notRunning.tokens.accent
            selectedTextColor: notRunning.tokens.accentInk
        }
    }
}
