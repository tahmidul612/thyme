pragma ComponentBehavior: Bound

import QtQuick

// "Do next": the ranked tasks with complete and snooze, the folded count, the
// routine line with Catch up, and the calm empty state.
Column {
    id: list

    property var tokens
    property var day
    property var actions
    property int maxRows: 5

    property var hidden: ({})
    property string snoozeId: ""

    readonly property var ranked: (day && day.ranked ? day.ranked : []).filter(t => !hidden[t.task_id])
    readonly property var routine: day && day.routine ? day.routine : null

    function hide(id, on) {
        const h = Object.assign({}, hidden)
        if (on)
            h[id] = true
        else
            delete h[id]
        hidden = h
    }

    // A new payload from the daemon replaces the optimistic state.
    onDayChanged: {
        hidden = ({})
        snoozeId = ""
    }

    spacing: 0

    Item {
        width: list.width
        height: 26

        PText {
            anchors.baseline: parent.bottom
            anchors.baselineOffset: -8
            tokens: list.tokens
            text: i18n("Do next")
            size: 14
            font.weight: Font.DemiBold
            Accessible.role: Accessible.Heading
        }
        PText {
            anchors.right: parent.right
            anchors.baseline: parent.bottom
            anchors.baselineOffset: -8
            visible: list.ranked.length > 0
            tokens: list.tokens
            text: i18np("ranked · %1 left", "ranked · %1 left", list.ranked.length)
            size: 12
            color: list.tokens.fg3
        }
    }

    Repeater {
        model: list.ranked.slice(0, list.maxRows)

        TaskRow {
            id: taskRow
            required property var modelData
            width: list.width
            tokens: list.tokens
            task: modelData
            snoozing: list.snoozeId === modelData.task_id
            onSnoozeToggled: list.snoozeId = (list.snoozeId === modelData.task_id ? "" : modelData.task_id)
            onCompleteRequested: id => {
                if (!list.actions)
                    return
                list.actions.complete(id, ok => {
                    if (!ok)
                        taskRow.restore()
                })
            }
            onSnoozeRequested: (id, preset) => {
                list.snoozeId = ""
                if (!list.actions)
                    return
                list.actions.snooze(id, preset, ok => {
                    if (!ok)
                        taskRow.restore()
                })
            }
            onGone: id => list.hide(id, true)
        }
    }

    PText {
        readonly property int more: Math.max(0, list.ranked.length - list.maxRows) + (list.day && list.day.folded ? list.day.folded : 0)
        visible: more > 0
        topPadding: 8
        tokens: list.tokens
        text: i18np("+%1 more, folded", "+%1 more, folded", more)
        size: 12.5
        color: list.tokens.fg3
    }

    // Empty day: nothing ranked.
    Column {
        objectName: "emptyDay"
        visible: list.ranked.length === 0
        width: list.width
        topPadding: 14
        spacing: 4

        PText {
            tokens: list.tokens
            text: i18n("Nothing left today")
            size: 18
            font.weight: Font.DemiBold
        }
        PText {
            width: parent.width
            wrapMode: Text.Wrap
            tokens: list.tokens
            text: list.routine && list.routine.done > 0
                  ? i18np("%1 routine step done. The rest of the day is yours.", "%1 routine steps done. The rest of the day is yours.", list.routine.done)
                  : i18n("The rest of the day is yours.")
            size: 13.5
            color: list.tokens.fg2
        }
    }

    // Routine progress and the catch-up chip.
    Item {
        visible: list.routine !== null && list.routine.total > 0
        width: list.width
        height: 44

        Rectangle {
            y: 8
            width: parent.width
            height: 1
            color: list.tokens.line
        }
        Row {
            y: 18
            spacing: 8
            Num {
                anchors.verticalCenter: parent.verticalCenter
                tokens: list.tokens
                text: list.routine ? list.routine.done + "/" + list.routine.total : ""
                size: 17
                weight: Font.DemiBold
            }
            PText {
                anchors.verticalCenter: parent.verticalCenter
                tokens: list.tokens
                text: i18n("routine")
                size: 13
                color: list.tokens.fg2
            }
            PText {
                anchors.verticalCenter: parent.verticalCenter
                visible: list.routine && list.routine.missed > 0
                tokens: list.tokens
                text: list.routine ? "· " + i18np("%1 missed", "%1 missed", list.routine.missed) : ""
                size: 13
                color: list.tokens.warn
            }
        }
        HButton {
            anchors.right: parent.right
            y: 14
            visible: list.routine && list.routine.missed > 0
            tokens: list.tokens
            kind: "accent"
            text: i18n("Catch up")
            Accessible.description: i18n("Move missed routine steps to their next time")
            onClicked: if (list.actions) list.actions.catchUp()
        }
    }
}
