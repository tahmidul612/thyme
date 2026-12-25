pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Effects

// The pinned Hearth card: surface, 1.5 px ink outline, a 2 px ink line offset
// below (the "drawn" look), a soft shadow and the pin.
Item {
    id: card

    property var tokens
    property bool pinned: true
    property bool shadow: true
    default property alias content: body.data
    property real padLeft: 28
    property real padRight: 28
    property real padTop: 30
    property real padBottom: 18

    implicitWidth: body.childrenRect.width + padLeft + padRight
    implicitHeight: body.childrenRect.height + padTop + padBottom

    // The shadow has its own source: without shader support an effect draws
    // nothing, and that must not take the ink line with it.
    Rectangle {
        anchors.fill: offsetLine
        visible: card.shadow
        radius: face.radius
        color: offsetLine.color
        layer.enabled: true
        layer.effect: MultiEffect {
            shadowEnabled: true
            shadowColor: card.tokens ? card.tokens.shadow : "#73000000"
            shadowVerticalOffset: 22
            shadowBlur: 1.0
            blurMax: 50
        }
    }
    Rectangle {
        id: offsetLine
        anchors.fill: face
        anchors.topMargin: 2
        anchors.bottomMargin: -2
        radius: face.radius
        color: card.tokens ? card.tokens.ink : "black"
    }

    Rectangle {
        id: face
        anchors.fill: parent
        radius: 14
        color: card.tokens ? card.tokens.surface : "#2a1b13"
        border.width: 1.5
        border.color: card.tokens ? card.tokens.ink : "black"
    }

    Item {
        id: body
        anchors.fill: parent
        anchors.leftMargin: card.padLeft
        anchors.rightMargin: card.padRight
        anchors.topMargin: card.padTop
        anchors.bottomMargin: card.padBottom
    }

    Rectangle {
        visible: card.pinned
        width: 14
        height: 14
        radius: 7
        x: (card.width - width) / 2
        y: -7
        color: card.tokens ? card.tokens.pin : "red"
        border.width: 1.5
        border.color: card.tokens ? card.tokens.ink : "black"
        Accessible.ignored: true
    }
}
