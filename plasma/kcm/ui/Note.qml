import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

// A line of explanation below a setting.
QQC2.Label {
    Layout.fillWidth: true
    Layout.maximumWidth: Kirigami.Units.gridUnit * 24
    font: Kirigami.Theme.smallFont
    color: Kirigami.Theme.disabledTextColor
    textFormat: Text.PlainText
    wrapMode: Text.Wrap
}
