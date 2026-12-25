pragma ComponentBehavior: Bound

import QtQuick

// One Ahead row: time, a kind marker (square for tasks, round otherwise), title.
Row {
    id: aheadItem

    property var tokens
    property var item
    property real size: 14

    readonly property string kind: item ? item.kind : "task"

    spacing: 0
    Accessible.role: Accessible.ListItem
    Accessible.name: (item.time ? item.time + ", " : "") + item.title

    Num {
        width: 46 * (aheadItem.size / 14)
        tokens: aheadItem.tokens
        text: aheadItem.item.time || ""
        size: aheadItem.size
        color: aheadItem.tokens.fg3
    }
    Rectangle {
        anchors.verticalCenter: parent.verticalCenter
        width: 8
        height: 8
        radius: aheadItem.kind === "task" ? 2 : 4
        color: aheadItem.kind === "task" ? aheadItem.tokens.calTask
             : (aheadItem.kind === "bin" ? aheadItem.tokens.calWork : aheadItem.tokens.calHome)
    }
    PText {
        leftPadding: 8
        width: aheadItem.width - 46 * (aheadItem.size / 14) - 8
        tokens: aheadItem.tokens
        text: aheadItem.item.title
        size: aheadItem.size
        lineHeight: 1.15
    }
}
