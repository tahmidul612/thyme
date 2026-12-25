import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kquickcontrols as KQuickControls

// One calendar of a CalDAV account.
RowLayout {
    id: row

    required property var calendar
    required property bool accountHidden
    signal edited(string key, var value)

    spacing: Kirigami.Units.largeSpacing

    KQuickControls.ColorButton {
        color: row.calendar.calendar_color ?? "transparent"
        showAlphaChannel: false
        dialogTitle: i18nc("@title:window", "Calendar colour")
        onAccepted: color => row.edited("calendar_color", color.toString().toLowerCase())
    }
    ColumnLayout {
        spacing: 0

        // The name comes from the server, and others can choose it.
        QQC2.Label {
            Layout.fillWidth: true
            text: row.calendar.name ?? ""
            textFormat: Text.PlainText
            elide: Text.ElideRight
        }
        QQC2.Label {
            Layout.fillWidth: true
            text: row.calendar.own ? i18nc("a calendar of the user's own", "Yours") : i18nc("a calendar of someone else", "Shared with you")
            font: Kirigami.Theme.smallFont
            color: Kirigami.Theme.disabledTextColor
        }
    }
    QQC2.CheckBox {
        id: sync

        text: i18nc("@option:check", "Sync")
        checked: !(row.calendar.disabled ?? false)
        Accessible.name: i18nc("@option:check %1 is a calendar", "Sync %1", row.calendar.name ?? "")
        onToggled: row.edited("disabled", !checked)
    }
    QQC2.CheckBox {
        text: i18nc("@option:check", "On the lock screen")
        enabled: sync.checked && !row.accountHidden
        checked: !row.accountHidden && !(row.calendar.lock_hidden ?? true)
        Accessible.name: i18nc("@option:check %1 is a calendar", "Show %1 on the lock screen", row.calendar.name ?? "")
        onToggled: row.edited("lock_hidden", !checked)
    }
}
