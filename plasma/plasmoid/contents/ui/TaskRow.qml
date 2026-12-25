pragma ComponentBehavior: Bound

import QtQuick

import "Glyphs.js" as Glyphs
import "Icons.js" as Icons

// A ranked task: check to complete (the check fills, then the row leaves),
// or open the snooze chips. Overdue shows a clock icon as well as the colour.
Item {
    id: row

    property var tokens
    property var task
    property bool snoozing: false
    // Set by the list: checked and on its way out. Clearing it brings the row back.
    property bool done: false
    // The daemon refuses to snooze repeating tasks. One before v0.2 doesn't say
    // which they are, so the button stays and a refusal is explained.
    readonly property bool canSnooze: task.recurring !== true
    readonly property bool holdsFocus: check.activeFocus || snoozeButton.activeFocus || chips.holdsFocus

    signal completeRequested()
    signal snoozeRequested(string preset)
    signal snoozeToggled()
    signal gone(string taskId)

    function takeFocus() {
        check.forceActiveFocus(Qt.TabFocusReason)
    }

    // Deferred: with motion off the exit ends at once, inside `done`'s own binding.
    onDoneChanged: Qt.callLater(settle)

    function settle() {
        if (done) {
            exitAnim.restart()
        } else {
            exitAnim.stop()
            opacity = 1
            slide.x = 0
        }
    }

    // Escape closes the snooze chips first, then (unhandled) the popup.
    Keys.onEscapePressed: event => {
        event.accepted = snoozing
        if (snoozing) {
            snoozeButton.forceActiveFocus(Qt.TabFocusReason)
            snoozeToggled()
        }
    }

    objectName: "taskRow-" + (task ? task.task_id : "")
    implicitHeight: col.implicitHeight + 18
    Accessible.role: Accessible.ListItem
    Accessible.name: task.title + ", " + (task.overdue ? i18n("overdue") + ", " : "") + task.meta

    transform: Translate { id: slide }

    Rectangle {
        width: parent.width
        height: 1
        color: row.tokens.line
    }

    Column {
        id: col
        y: 9
        width: parent.width
        spacing: 8

        Row {
            width: parent.width
            spacing: 10

            HButtonCheck {
                id: check
                objectName: "check"
                tokens: row.tokens
                checked: row.done
                Accessible.name: i18n("Complete %1", row.task.title)
                onClicked: if (!row.done) row.completeRequested()
            }

            Column {
                width: parent.width - check.width - 10 - (row.canSnooze ? snoozeButton.width + 10 : 0)
                spacing: 1

                PText {
                    width: parent.width
                    tokens: row.tokens
                    text: row.task.title
                    size: 14
                    wrapMode: Text.Wrap
                    maximumLineCount: 2
                    lineHeight: 1.1
                    color: row.done ? row.tokens.fg3 : row.tokens.fg
                    font.strikeout: row.done
                }
                Row {
                    spacing: 5
                    width: parent.width

                    Icon {
                        visible: row.task.overdue === true
                        anchors.verticalCenter: parent.verticalCenter
                        path: Icons.clock
                        size: 12 * row.tokens.s
                        strokeWidth: 2.4
                        color: row.tokens.warn
                    }
                    PText {
                        width: parent.width - (row.task.overdue ? 12 * row.tokens.s + 5 : 0)
                        tokens: row.tokens
                        text: row.task.meta || row.task.reason || ""
                        size: 12
                        color: row.task.overdue ? row.tokens.warn : row.tokens.fg3
                    }
                }
            }

            HButton {
                id: snoozeButton
                objectName: "snooze"
                visible: row.canSnooze
                tokens: row.tokens
                kind: "ghost"
                iconPath: Glyphs.snooze
                tip: i18n("Snooze %1", row.task.title)
                checkable: false
                Accessible.description: row.snoozing ? i18n("Snooze options shown") : ""
                onClicked: row.snoozeToggled()
            }
        }

        Flow {
            id: chips
            readonly property bool holdsFocus: activeFocusIn(children)
            function activeFocusIn(items) {
                for (let i = 0; i < items.length; ++i)
                    if (items[i].activeFocus)
                        return true
                return false
            }
            visible: row.snoozing && row.canSnooze && !row.done
            x: check.width + 10
            width: parent.width - x
            spacing: 6

            Repeater {
                model: [
                    { preset: "later_today", label: i18n("Later today") },
                    { preset: "tomorrow", label: i18n("Tomorrow") },
                    { preset: "next_week", label: i18n("Next week") }
                ]
                HButton {
                    required property var modelData
                    objectName: "snooze-" + modelData.preset
                    tokens: row.tokens
                    kind: "chip"
                    text: modelData.label
                    onClicked: if (!row.done) row.snoozeRequested(modelData.preset)
                }
            }
        }
    }

    SequentialAnimation {
        id: exitAnim
        PauseAnimation { duration: row.tokens.exitDelay }
        ParallelAnimation {
            NumberAnimation { target: row; property: "opacity"; to: 0; duration: row.tokens.exit; easing.type: Easing.InQuint }
            NumberAnimation { target: slide; property: "x"; to: 12; duration: row.tokens.exit; easing.type: Easing.InQuint }
        }
        ScriptAction { script: row.gone(row.task.task_id) }
    }
}
