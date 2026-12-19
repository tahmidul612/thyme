// One ranked task: rank numeral, title, reason. A warning reason also gets a
// ring marker, so it doesn't rely on colour alone.
import QtQuick

Item {
    id: row
    property string rank: "01"
    property string title: ""
    property string reason: ""
    property bool warn: false
    property bool first: false
    property int titleSize: 19
    property int reasonSize: 15

    implicitHeight: col.implicitHeight + 26

    Rectangle { width: parent.width; height: 1; color: Theme.line }

    NumText {
        x: 0
        y: 13
        width: 30
        text: row.rank
        numSize: 24
        numWeight: 500
        color: row.first ? Theme.accent : Theme.fg3
    }

    Column {
        id: col
        x: 42
        y: 13
        width: parent.width - 42
        spacing: 4

        PlainText {
            width: parent.width
            text: row.title
            font.pixelSize: row.titleSize
            font.weight: Font.DemiBold
        }

        Row {
            spacing: 7
            visible: row.reason.length > 0
            width: parent.width

            Rectangle {
                visible: row.warn
                anchors.verticalCenter: parent.verticalCenter
                width: 9; height: 9; radius: 4.5
                color: "transparent"
                border.width: 2
                border.color: Theme.warn
            }

            PlainText {
                width: parent.width - (row.warn ? 16 : 0)
                text: row.reason
                font.pixelSize: row.reasonSize
                color: row.warn ? Theme.warn : Theme.fg2
            }
        }
    }
}
