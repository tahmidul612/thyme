pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Shapes

import "Icons.js" as Icons
import "Phrases.js" as Phrases

// The dashed "Offline · updated 42 min ago" chip: offline, stale, or a daemon
// that has stopped answering ("silent", set by AgendaClient).
Item {
    id: chip

    property var tokens
    property var sync

    readonly property bool shown: sync !== null && sync !== undefined && ["offline", "stale", "silent"].indexOf(sync.state) >= 0

    objectName: "syncChip"
    visible: shown
    implicitWidth: label.implicitWidth + 13 * tokens.s + 6 + 20
    implicitHeight: Math.round(24 * tokens.s)
    Accessible.role: Accessible.StaticText
    Accessible.name: label.text

    Shape {
        anchors.fill: parent
        preferredRendererType: Shape.CurveRenderer
        ShapePath {
            strokeColor: chip.tokens.fg3
            strokeWidth: 1.5
            strokeStyle: ShapePath.DashLine
            dashPattern: [3, 2.5]
            fillColor: "transparent"
            PathRectangle {
                x: 0.75
                y: 0.75
                width: chip.width - 1.5
                height: chip.height - 1.5
                radius: chip.height / 2
            }
        }
    }
    Row {
        id: row
        anchors.centerIn: parent
        spacing: 6
        Icon {
            anchors.verticalCenter: parent.verticalCenter
            path: Icons.offline
            size: 13 * chip.tokens.s
            strokeWidth: 2.2
            color: chip.tokens.fg2
        }
        PText {
            id: label
            anchors.verticalCenter: parent.verticalCenter
            tokens: chip.tokens
            width: Math.min(implicitWidth, chip.width - 20 - 13 * chip.tokens.s - 6)
            size: 12
            color: chip.tokens.fg2
            text: Phrases.syncLabel(chip.sync)
        }
    }
}
