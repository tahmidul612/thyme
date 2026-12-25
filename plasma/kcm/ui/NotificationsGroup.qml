import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Kirigami.FormLayout {
    id: group

    readonly property var values: kcm.values

    QQC2.CheckBox {
        id: briefing

        Kirigami.FormData.label: i18nc("@label", "Morning:")
        text: i18nc("@option:check", "Your day at the first unlock")
        checked: group.values["nudges.briefing"] ?? false
        onToggled: kcm.set("nudges.briefing", checked)
    }
    TimeRange {
        enabled: briefing.checked
        name: i18nc("@label", "Morning briefing")
        from: group.values["nudges.briefing_from"] ?? ""
        until: group.values["nudges.briefing_until"] ?? ""
        onFromEdited: time => kcm.set("nudges.briefing_from", time)
        onUntilEdited: time => kcm.set("nudges.briefing_until", time)
    }
    Note {
        text: i18n("The first event, the next routine item, anything late and the top 3 tasks. An earlier unlock counts as the night before.")
    }

    Item {
        Kirigami.FormData.isSection: true
    }

    QQC2.CheckBox {
        id: headsUp

        Kirigami.FormData.label: i18nc("@label", "During the day:")
        text: i18nc("@option:check", "Before an event starts")
        checked: group.values["nudges.heads_up"] ?? false
        onToggled: kcm.set("nudges.heads_up", checked)
    }
    QQC2.SpinBox {
        enabled: headsUp.checked
        from: 1
        to: 120
        value: group.values["nudges.heads_up_min"] ?? 10
        textFromValue: value => i18np("%1 minute before", "%1 minutes before", value)
        valueFromText: text => parseInt(text) || 10
        Accessible.name: i18n("How long before an event")
        onValueModified: kcm.set("nudges.heads_up_min", value)
    }
    QQC2.CheckBox {
        text: i18nc("@option:check", "When a routine item or urgent task is late")
        checked: group.values["nudges.drift"] ?? false
        onToggled: kcm.set("nudges.drift", checked)
    }
    Note {
        text: i18np("%1 minute after its time, if you haven't checked it off.", "%1 minutes after its time, if you haven't checked it off.", group.values["routine.grace_min"] ?? 15)
    }

    Item {
        Kirigami.FormData.isSection: true
    }

    RowLayout {
        Kirigami.FormData.label: i18nc("@label", "Evening:")
        spacing: Kirigami.Units.smallSpacing

        QQC2.CheckBox {
            id: summary

            text: i18nc("@option:check followed by a time", "A summary of the day at")
            checked: group.values["nudges.summary"] ?? false
            onToggled: kcm.set("nudges.summary", checked)
        }
        TimeField {
            enabled: summary.checked
            time: group.values["nudges.summary_at"] ?? ""
            Accessible.name: i18n("Time of the summary")
            onEdited: time => kcm.set("nudges.summary_at", time)
        }
    }

    Item {
        Kirigami.FormData.isSection: true
    }

    QQC2.CheckBox {
        Kirigami.FormData.label: i18nc("@label", "Meetings:")
        text: i18nc("@option:check", "Turn on Do Not Disturb during online meetings")
        checked: group.values["nudges.dnd"] ?? false
        onToggled: kcm.set("nudges.dnd", checked)
    }
    Note {
        text: i18n("For events with a meeting link, up to 4 hours long.")
    }

    Item {
        Kirigami.FormData.isSection: true
    }

    Note {
        text: i18n("Nothing is sent while the screen is locked, during night hours, or when the lock view is off.")
    }
}
