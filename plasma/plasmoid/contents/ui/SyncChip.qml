pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Shapes

import "Icons.js" as Icons

// The dashed "Offline · updated 42 min ago" chip next to the date.
Item {
    id: chip

    property var tokens
    property var sync

    readonly property bool shown: sync !== null && sync !== undefined && (sync.state === "offline" || sync.state === "stale")

    objectName: "syncChip"
    visible: shown
    implicitWidth: row.implicitWidth + 20
    implicitHeight: 24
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
            size: 13
            strokeWidth: 2.2
            color: chip.tokens.fg2
        }
        PText {
            id: label
            anchors.verticalCenter: parent.verticalCenter
            tokens: chip.tokens
            size: 12
            color: chip.tokens.fg2
            text: {
                if (!chip.sync)
                    return ""
                const ago = chip.sync.updated_min_ago
                const when = ago === null || ago === undefined ? "" : " · " + i18np("updated %1 min ago", "updated %1 min ago", ago)
                return (chip.sync.state === "offline" ? i18n("Offline") : i18n("Stale")) + when
            }
        }
    }
}
