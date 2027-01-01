pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Kirigami.FormLayout {
    id: group

    readonly property var values: kcm.values
    readonly property list<string> week: ["mon", "tue", "wed", "thu", "fri", "sat", "sun"]
    // What work hours start as when they are turned on for the first time.
    readonly property var hours: values["ranking.work_hours"] ?? {
        enabled: false,
        days: ["mon", "tue", "wed", "thu", "fri"],
        start: "09:00",
        end: "17:00",
        projects: [],
        labels: []
    }
    // No days in the file means every day.
    readonly property var workDays: hours.days.length > 0 ? hours.days : week

    function dayName(index: int, format: int): string {
        return Qt.locale().standaloneDayName((index + 1) % 7, format);
    }

    function setHours(key: string, value: var): void {
        const next = Object.assign({}, hours);
        next[key] = value;
        kcm.set("ranking.work_hours", next);
    }

    Connections {
        target: kcm

        function onLearningReset(forGood: bool): void {
            resetNote.text = forGood ? i18n("Forgotten. Tasks are in the plain order again.") : i18n("Forgotten until Thyme restarts: the saved file could not be removed.");
        }
    }

    QQC2.CheckBox {
        Kirigami.FormData.label: i18nc("@label", "Shared projects:")
        text: i18nc("@option:check", "Also show tasks assigned to other people")
        checked: group.values["general.show_others_tasks"] ?? false
        onToggled: kcm.set("general.show_others_tasks", checked)
    }

    Item {
        Kirigami.FormData.isSection: true
    }

    QQC2.CheckBox {
        id: learn

        Kirigami.FormData.label: i18nc("@label", "Task order:")
        text: i18nc("@option:check", "Learn from the tasks I complete and snooze")
        checked: group.values["ranking.learn"] ?? true
        onToggled: kcm.set("ranking.learn", checked)
    }
    Note {
        readonly property int events: kcm.learning.events ?? 0

        text: !learn.checked ? i18n("What was learned is kept, but not used.") : kcm.learning.active ? i18np("Learned from %1 task so far.", "Learned from %1 tasks so far.", events) : i18np("Learned from %1 task so far. It starts to count after 50.", "Learned from %1 tasks so far. It starts to count after 50.", events)
    }
    QQC2.Button {
        icon.name: "edit-clear-history"
        text: i18nc("@action:button", "Forget What Was Learned…")
        enabled: (kcm.learning.events ?? 0) > 0
        onClicked: confirm.open()

        Kirigami.PromptDialog {
            id: confirm

            // Not the button, which would squeeze the dialog to its own size.
            parent: group.QQC2.Overlay.overlay
            title: i18nc("@title:window", "Forget what was learned?")
            subtitle: i18n("Thyme goes back to its plain rules and starts learning again. This happens at once and can't be undone.")
            standardButtons: Kirigami.Dialog.Cancel
            customFooterActions: Kirigami.Action {
                icon.name: "edit-clear-history"
                text: i18nc("@action:button", "Forget")
                onTriggered: {
                    confirm.close();
                    kcm.resetLearning();
                }
            }
        }
    }
    Note {
        id: resetNote

        visible: text.length > 0
    }

    Item {
        Kirigami.FormData.isSection: true
    }

    QQC2.CheckBox {
        id: work

        Kirigami.FormData.label: i18nc("@label", "Work hours:")
        text: i18nc("@option:check", "Put work tasks first during work hours")
        checked: group.hours.enabled
        onToggled: group.setHours("enabled", checked)
    }
    TimeRange {
        enabled: work.checked
        name: i18nc("@label", "Work hours")
        from: group.hours.start
        until: group.hours.end
        onFromEdited: time => group.setHours("start", time)
        onUntilEdited: time => group.setHours("end", time)
    }
    RowLayout {
        enabled: work.checked
        spacing: 0

        Repeater {
            model: group.week

            QQC2.ToolButton {
                required property int index
                required property string modelData

                text: group.dayName(index, Locale.ShortFormat)
                checkable: true
                checked: group.workDays.includes(modelData)
                // The last day stays: none would mean every day.
                enabled: work.checked && !(checked && group.workDays.length === 1)
                Accessible.name: group.dayName(index, Locale.LongFormat)
                onToggled: group.setHours("days", group.week.filter(d => d === modelData ? checked : group.workDays.includes(d)))
            }
        }
    }
    NameList {
        Kirigami.FormData.label: i18nc("@label", "Work projects:")
        Kirigami.FormData.labelAlignment: Qt.AlignTop
        enabled: work.checked
        names: group.hours.projects
        suggestions: kcm.projects
        addText: i18nc("@action:button", "Add Project")
        onEdited: names => group.setHours("projects", names)
    }
    NameList {
        Kirigami.FormData.label: i18nc("@label", "Work labels:")
        Kirigami.FormData.labelAlignment: Qt.AlignTop
        enabled: work.checked
        names: group.hours.labels
        suggestions: kcm.labels
        addText: i18nc("@action:button", "Add Label")
        onEdited: names => group.setHours("labels", names)
    }
    Note {
        visible: work.checked && group.hours.projects.length === 0 && group.hours.labels.length === 0
        text: i18n("Work hours change nothing until you add a project or a label.")
    }

    Item {
        Kirigami.FormData.isSection: true
    }

    QQC2.CheckBox {
        Kirigami.FormData.label: i18nc("@label", "Routine:")
        text: i18nc("@option:check", "Repeating tasks with a time are routine")
        checked: group.values["routine.todoist_recurring_with_time"] ?? true
        onToggled: kcm.set("routine.todoist_recurring_with_time", checked)
    }
    QQC2.SpinBox {
        Kirigami.FormData.label: i18nc("@label:spinbox", "Counts as missed:")
        from: 0
        to: 240
        stepSize: 5
        value: group.values["routine.grace_min"] ?? 15
        textFromValue: value => i18np("%1 minute late", "%1 minutes late", value)
        valueFromText: text => parseInt(text) || 0
        onValueModified: kcm.set("routine.grace_min", value)
    }
    NameList {
        Kirigami.FormData.label: i18nc("@label", "Routine projects:")
        Kirigami.FormData.labelAlignment: Qt.AlignTop
        names: group.values["routine.projects"] ?? []
        suggestions: kcm.projects
        addText: i18nc("@action:button", "Add Project")
        onEdited: names => kcm.set("routine.projects", names)
    }
    NameList {
        Kirigami.FormData.label: i18nc("@label", "Routine labels:")
        Kirigami.FormData.labelAlignment: Qt.AlignTop
        names: group.values["routine.labels"] ?? []
        suggestions: kcm.labels
        addText: i18nc("@action:button", "Add Label")
        onEdited: names => kcm.set("routine.labels", names)
    }

    Item {
        Kirigami.FormData.isSection: true
    }

    QQC2.ComboBox {
        Kirigami.FormData.label: i18nc("@label:listbox", "Weekly review on:")
        model: group.week.map((day, index) => group.dayName(index, Locale.LongFormat))
        currentIndex: group.week.indexOf(group.values["review.day"] ?? "sun")
        onActivated: index => kcm.set("review.day", group.week[index])
    }
}
