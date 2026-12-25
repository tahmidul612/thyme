import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

RowLayout {
    id: range

    required property string from
    required property string until
    property string name
    signal fromEdited(string time)
    signal untilEdited(string time)

    spacing: Kirigami.Units.smallSpacing

    TimeField {
        time: range.from
        Accessible.name: i18nc("@label start of a time range, %1 is what for", "%1 from", range.name)
        onEdited: time => range.fromEdited(time)
    }
    QQC2.Label {
        text: i18nc("@label between two times: 09:00 to 17:00", "to")
    }
    TimeField {
        time: range.until
        Accessible.name: i18nc("@label end of a time range, %1 is what for", "%1 until", range.name)
        onEdited: time => range.untilEdited(time)
    }
}
