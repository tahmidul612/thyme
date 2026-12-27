pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

ColumnLayout {
    id: group

    readonly property var values: kcm.values
    readonly property var hiddenProjects: values["lock.hidden_projects"] ?? []
    readonly property bool night: !!values["lock.night_start"] && !!values["lock.night_end"]

    // What night hours start as when they are turned on: the ones just turned
    // off, if any.
    property list<string> nightHours: ["22:30", "06:30"]

    spacing: Kirigami.Units.largeSpacing

    Repeater {
        model: kcm.renamedProjects.length

        Kirigami.InlineMessage {
            id: renamed

            required property int index
            readonly property string hiddenAs: kcm.renamedProjects[index]?.hidden_as ?? ""
            readonly property string name: kcm.renamedProjects[index]?.name ?? ""

            // The text can hold markup, and a project can be named by others.
            function plain(s: string): string {
                return s.replace(/&/g, "&amp;").replace(/</g, "&lt;");
            }

            Layout.fillWidth: true
            visible: true
            type: Kirigami.MessageType.Information
            text: i18n("The hidden project “%1” is now called “%2”. It is still hidden. Add the new name to the list, and keep the old one if another project has it.", plain(hiddenAs), plain(name))
            actions: Kirigami.Action {
                icon.name: "list-add"
                text: i18nc("@action:button", "Add the New Name")
                // Never in place of the old name: a second project that has it
                // would appear on the lock screen.
                onTriggered: kcm.set("lock.hidden_projects", [...group.hiddenProjects, renamed.name])
            }
        }
    }

    Kirigami.FormLayout {
        Layout.fillWidth: true

        QQC2.CheckBox {
            id: titles

            Kirigami.FormData.label: i18nc("@label", "Privacy:")
            text: i18nc("@option:check", "Show titles of events and tasks")
            checked: group.values["lock.titles"] ?? true
            onToggled: kcm.set("lock.titles", checked)
        }
        Note {
            text: titles.checked ? i18n("Anyone who can see your locked screen can read them.") : i18n("Only “Event”, “Task” or “Routine” and the times are shown.")
        }

        Item {
            Kirigami.FormData.isSection: true
        }

        NameList {
            Kirigami.FormData.label: i18nc("@label", "Hidden projects:")
            Kirigami.FormData.labelAlignment: Qt.AlignTop
            names: group.hiddenProjects
            suggestions: kcm.projects
            addText: i18nc("@action:button", "Hide Project")
            onEdited: names => kcm.set("lock.hidden_projects", names)
        }
        Note {
            text: i18n("Tasks from these Todoist projects never show on the lock screen. To hide a calendar, open its account.")
        }

        Item {
            Kirigami.FormData.isSection: true
        }

        QQC2.CheckBox {
            id: nightBox

            Kirigami.FormData.label: i18nc("@label", "Night hours:")
            text: i18nc("@option:check", "Dim the screen to a clock at night")
            checked: group.night
            onToggled: {
                const on = checked;
                if (!on)
                    group.nightHours = [group.values["lock.night_start"], group.values["lock.night_end"]];
                kcm.set("lock.night_start", on ? group.nightHours[0] : null);
                kcm.set("lock.night_end", on ? group.nightHours[1] : null);
            }
        }
        TimeRange {
            enabled: group.night
            name: i18nc("@label", "Night hours")
            from: group.values["lock.night_start"] ?? group.nightHours[0]
            until: group.values["lock.night_end"] ?? group.nightHours[1]
            onFromEdited: time => kcm.set("lock.night_start", time)
            onUntilEdited: time => kcm.set("lock.night_end", time)
        }
        Note {
            text: i18n("Shows only a dim clock and the next routine step. Thyme's notifications wait too.")
        }
    }
}
