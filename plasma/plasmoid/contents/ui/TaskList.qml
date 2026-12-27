pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Templates as T

// "Do next": the ranked tasks with complete and snooze, the folded count, the
// routine line with Catch up, and the calm empty state.
Column {
    id: list

    property var tokens
    property var day
    property var actions
    property int maxRows: 5

    // Task id → "leaving" (animating out) or "gone"; and the ids whose answer
    // is still on its way. A failed action clears both, so the row comes back.
    property var state_: ({})
    property var pending: ({})
    property string snoozeId: ""
    // The row that holds the keyboard focus, to give it back after a rebuild.
    property int focusIndex: -1

    // Compared as text, so a poll that changes nothing keeps the rows (and the
    // keyboard focus and open snooze chips) as they are. A new list waits for a
    // row that is leaving, so the exit animation isn't cut short.
    readonly property string latestJson: JSON.stringify(day && day.ranked ? day.ranked : [])
    readonly property bool settling: Object.keys(state_).some(id => state_[id] === "leaving")
    property string shownJson: "[]"
    readonly property var allRanked: JSON.parse(shownJson)
    readonly property var ranked: allRanked.filter(t => state_[t.task_id] !== "gone")
    readonly property var routine: day && day.routine ? day.routine : null

    signal failed(string text)

    Binding {
        list.shownJson: list.latestJson
        when: !list.settling
        restoreMode: Binding.RestoreNone
    }

    function mark(id, what) {
        const next = Object.assign({}, state_)
        if (what === "")
            delete next[id]
        else
            next[id] = what
        state_ = next
    }

    function track(id, on) {
        const next = Object.assign({}, pending)
        if (on)
            next[id] = true
        else
            delete next[id]
        pending = next
    }

    function send(task, run, refused) {
        const id = task.task_id
        snoozeId = ""
        if (!actions || pending[id])
            return
        mark(id, "leaving")
        track(id, true)
        run((ok, answered) => {
            list.track(id, false)
            if (ok)
                return
            list.mark(id, "")
            list.failed(answered === false ? i18n("Thyme didn't answer, so “%1” may not have changed.", task.title) : refused)
        })
    }

    // A new payload replaces the optimistic state, except for tasks whose
    // answer hasn't come yet.
    onDayChanged: {
        const keep = {}
        for (const id in state_)
            if (pending[id] || state_[id] === "leaving")
                keep[id] = state_[id]
        state_ = keep
    }

    // Runs after any focus change in a row: when the focused row was removed
    // or rebuilt, its successor takes the focus.
    function keepFocus() {
        if (focusIndex < 0)
            return
        for (let i = 0; i < rows.count; ++i) {
            const r = rows.itemAt(i) as TaskRow
            if (r && r.holdsFocus) {
                focusIndex = i
                return
            }
        }
        const now = list.Window.activeFocusItem
        if ((now as T.AbstractButton) !== null) { // moved on to another button
            focusIndex = -1
            return
        }
        const r = rows.itemAt(Math.min(focusIndex, rows.count - 1)) as TaskRow
        if (r)
            r.takeFocus()
        else
            focusIndex = -1
    }

    spacing: 0

    Item {
        width: list.width
        height: Math.round(26 * list.tokens.s)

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
        id: rows
        onItemAdded: if (list.focusIndex >= 0) Qt.callLater(list.keepFocus)
        model: list.ranked.slice(0, list.maxRows)

        TaskRow {
            id: taskRow
            required property var modelData
            required property int index
            width: list.width
            tokens: list.tokens
            task: modelData
            snoozing: list.snoozeId === modelData.task_id
            done: list.state_[modelData.task_id] === "leaving"
            onHoldsFocusChanged: {
                if (holdsFocus)
                    list.focusIndex = index
                else
                    Qt.callLater(list.keepFocus)
            }
            onSnoozeToggled: list.snoozeId = (list.snoozeId === modelData.task_id ? "" : modelData.task_id)
            onCompleteRequested: list.send(modelData, done => list.actions.complete(modelData.task_id, done),
                                           i18n("Couldn't complete “%1”. It may have changed somewhere else, so check your list.", modelData.title))
            onSnoozeRequested: preset => list.send(modelData, done => list.actions.snooze(modelData.task_id, preset, done),
                                                   modelData.recurring === false
                                                   ? i18n("Couldn't snooze “%1”. It may have changed somewhere else, so check your list.", modelData.title)
                                                   : i18n("Couldn't snooze “%1”. Repeating tasks can't be snoozed yet.", modelData.title))
            onGone: id => list.mark(id, "gone")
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

        Illustration {
            objectName: "illustration"
            tokens: list.tokens
            name: list.ranked.length === 0 ? "nothing-left" : ""
        }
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

    Item {
        visible: routineLine.visible
        width: 1
        height: 8
    }

    RoutineLine {
        id: routineLine
        visible: list.routine !== null && list.routine.total > 0
        width: list.width
        tokens: list.tokens
        routine: list.routine
        label: i18n("routine")
        missedText: list.routine ? i18np("%1 missed", "%1 missed", list.routine.missed) : ""
        missed: list.routine ? list.routine.missed : 0
        size: 13
        ruled: true
        actions: list.actions
        onFailed: text => list.failed(text)
    }
}
