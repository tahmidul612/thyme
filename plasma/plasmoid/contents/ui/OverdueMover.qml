pragma ComponentBehavior: Bound

import QtQuick

// "Move all to today": the state behind the button, kept apart from its looks.
// It changes many tasks at once and can't be undone, so it asks first, and it
// only ever reports what the daemon has confirmed.
//
// Plasma's D-Bus module can't set a call timeout, and gives up after 25 s while
// the daemon works on. From then on the count in the day's payload is followed.
Item {
    id: mover

    property var actions
    property int overdue: 0
    // `overdue_movable`; 0 from a daemon that can't move them.
    property int movable: 0

    // "idle" → "confirm" → "moving" → ("waiting", past the call timeout) → "idle"
    property string phase: "idle"
    property int total: 0
    readonly property bool busy: phase === "moving" || phase === "waiting"
    readonly property bool offered: movable > 0 || busy

    readonly property string label: {
        if (phase === "confirm")
            return i18np("Yes, move %1 task", "Yes, move %1 tasks", total)
        if (busy)
            return movable > 0 && movable < total ? i18n("Moved %1 of %2…", total - movable, total)
                                                  : i18np("Moving %1 task…", "Moving %1 tasks…", total)
        return movable === overdue ? i18np("Move %1 to today", "Move all %1 to today", movable)
                                   : i18np("Move %1 to today", "Move %1 to today", movable)
    }
    // A line for beside the button; "" when idle.
    readonly property string explanation: {
        if (phase === "confirm")
            return i18np("This changes the date of %1 task in Todoist. There is no undo.",
                         "This changes the dates of %1 tasks in Todoist. There is no undo.", total)
        if (phase === "waiting")
            return i18n("This is taking a while. Thyme is still working on it.")
        return ""
    }

    signal finished(string text, bool complete)

    property double armedAt: 0
    readonly property int minConfirmMs: 600

    function press() {
        if (phase === "idle" && movable > 0) {
            total = movable
            armedAt = Date.now()
            phase = "confirm"
        } else if (phase === "confirm" && Date.now() - armedAt >= minConfirmMs) {
            // A double click must not count as the question and its answer.
            start()
        }
    }

    function cancel() {
        if (phase === "confirm")
            phase = "idle"
    }

    function start() {
        if (!actions)
            return
        phase = "moving"
        actions.moveOverdue((moved, answered, timedOut) => {
            if (!mover || mover.phase !== "moving")
                return
            if (answered !== false)
                mover.report(Number(moved) || 0)
            else if (timedOut === true)
                mover.phase = "waiting"
            else
                mover.end(i18n("Thyme stopped answering, so only some tasks may have moved. Check your list before trying again."), false)
        })
    }

    function report(moved) {
        if (moved >= total)
            end(i18np("Moved %1 task to today.", "Moved %1 tasks to today.", moved), true)
        else if (moved > 0)
            end(i18n("Moved %1 of %2 tasks to today. The rest could not be confirmed; check your list.", moved, total), false)
        else
            end(i18n("No moves could be confirmed. Check your list before trying again."), false)
    }

    function end(text, complete) {
        phase = "idle"
        finished(text, complete)
    }

    onMovableChanged: {
        // The question was about another number of tasks: ask again.
        if (phase === "confirm" && movable !== total)
            phase = "idle"
        else if (phase === "waiting")
            movable === 0 ? end(i18n("No movable overdue tasks remain."), false) : giveUp.restart()
    }

    onPhaseChanged: if (phase === "waiting" && movable === 0) end(i18n("No movable overdue tasks remain."), false)

    // An unanswered question goes away.
    Timer {
        interval: 10000
        running: mover.phase === "confirm"
        onTriggered: mover.cancel()
    }
    Timer {
        interval: 5000
        repeat: true
        running: mover.phase === "waiting"
        onTriggered: if (mover.actions && mover.actions.refresh) mover.actions.refresh()
    }
    Timer {
        id: giveUp
        interval: 3 * 60 * 1000
        running: mover.phase === "waiting"
        onTriggered: mover.end(i18n("No word from Thyme yet: %1 of %2 tasks are still overdue. Check your list again later.", mover.movable, mover.total), false)
    }
}
