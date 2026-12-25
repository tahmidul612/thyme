import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

// A command to run in a terminal, with a button to copy it.
RowLayout {
    id: line

    required property string command

    spacing: Kirigami.Units.smallSpacing

    QQC2.TextField {
        Layout.fillWidth: true
        readOnly: true
        text: line.command
        font: Kirigami.Theme.fixedWidthFont
        Accessible.name: i18n("Command")
    }
    QQC2.Button {
        id: copy

        icon.name: copied.running ? "dialog-ok" : "edit-copy"
        text: i18nc("@action:button copy the command", "Copy")
        display: QQC2.AbstractButton.IconOnly
        QQC2.ToolTip.text: copied.running ? i18n("Copied") : copy.text
        QQC2.ToolTip.visible: hovered || copied.running
        onClicked: {
            kcm.copyText(line.command);
            copied.restart();
        }

        Timer {
            id: copied

            interval: 2000
        }
    }
}
