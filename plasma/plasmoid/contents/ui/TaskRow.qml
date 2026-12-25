pragma ComponentBehavior: Bound

import QtQuick

import "Icons.js" as Icons

// A ranked task: check to complete (the check fills, then the row leaves),
// or open the snooze chips. Overdue shows a clock icon as well as the colour.
Item {
    id: row

    property var tokens
    property var task
    property bool snoozing: false
    property bool done: false

    signal completeRequested(string taskId)
    signal snoozeRequested(string taskId, string preset)
    signal snoozeToggled()
    signal gone(string taskId)

    function leave() {
        done = true
        exitAnim.restart()
    }

    function restore() {
        exitAnim.stop()
        done = false
        opacity = 1
        slide.x = 0
    }

    objectName: "taskRow-" + (task ? task.task_id : "")
    implicitHeight: col.implicitHeight + 18
    Accessible.role: Accessible.ListItem
    Accessible.name: task.title + ", " + task.meta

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
                onClicked: {
                    if (row.done)
                        return
                    row.leave()
                    row.completeRequested(row.task.task_id)
                }
            }

            Column {
                width: parent.width - check.width - snoozeButton.width - 20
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
                        size: 12
                        strokeWidth: 2.4
                        color: row.tokens.warn
                    }
                    PText {
                        width: parent.width - (row.task.overdue ? 17 : 0)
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
                tokens: row.tokens
                kind: "ghost"
                iconPath: Icons.snooze
                tip: i18n("Snooze %1", row.task.title)
                checkable: false
                Accessible.description: row.snoozing ? i18n("Snooze options shown") : ""
                onClicked: row.snoozeToggled()
            }
        }

        Flow {
            visible: row.snoozing && !row.done
            x: 32
            width: parent.width - 32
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
                    onClicked: {
                        row.leave()
                        row.snoozeRequested(row.task.task_id, modelData.preset)
                    }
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
