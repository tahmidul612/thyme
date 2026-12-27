pragma ComponentBehavior: Bound

import QtQuick

// One Ahead row: time, a kind marker (square for tasks, round otherwise), title.
Item {
    id: aheadItem

    property var tokens
    property var item
    property real size: 14

    readonly property string kind: item ? item.kind : "task"

    readonly property real timeWidth: 46 * (size / 14) * tokens.s

    implicitHeight: title.implicitHeight
    Accessible.role: Accessible.ListItem
    Accessible.name: (item.time ? item.time + ", " : "") + item.title

    Num {
        anchors.baseline: title.baseline
        tokens: aheadItem.tokens
        text: aheadItem.item.time || ""
        size: aheadItem.size
        color: aheadItem.tokens.fg3
    }
    Rectangle {
        x: aheadItem.timeWidth
        anchors.verticalCenter: title.verticalCenter
        width: 8
        height: 8
        radius: aheadItem.kind === "task" ? 2 : 4
        color: aheadItem.kind === "task" ? aheadItem.tokens.calTask
             : (aheadItem.kind === "bin" ? aheadItem.tokens.calWork : aheadItem.tokens.calHome)
    }
    PText {
        id: title
        x: aheadItem.timeWidth + 16
        width: aheadItem.width - x
        tokens: aheadItem.tokens
        text: aheadItem.item.title
        size: aheadItem.size
        topPadding: 1
        bottomPadding: 1
    }
}
