import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

// An HH:MM time. `edited` fires only for a complete one; leaving the field
// with anything else puts the last good time back.
QQC2.TextField {
    id: field

    required property string time
    signal edited(string time)

    implicitWidth: Kirigami.Units.gridUnit * 4
    horizontalAlignment: Text.AlignHCenter
    inputMethodHints: Qt.ImhTime
    maximumLength: 5
    validator: RegularExpressionValidator {
        regularExpression: /([01][0-9]|2[0-3]):[0-5][0-9]/
    }
    color: acceptableInput ? Kirigami.Theme.textColor : Kirigami.Theme.negativeTextColor

    onTimeChanged: if (text !== time) {
        text = time;
    }
    onTextEdited: if (acceptableInput) {
        edited(text);
    }
    onActiveFocusChanged: if (!activeFocus && !acceptableInput) {
        text = time;
    }
    Component.onCompleted: text = time
}
