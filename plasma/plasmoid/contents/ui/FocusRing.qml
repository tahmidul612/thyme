pragma ComponentBehavior: Bound

import QtQuick

// The 2 px keyboard-focus ring around its parent.
Rectangle {
    property bool shown: false
    property color ringColor

    anchors.fill: parent
    anchors.margins: -3
    color: "transparent"
    border.width: 2
    border.color: ringColor
    visible: shown
    Accessible.ignored: true
}
