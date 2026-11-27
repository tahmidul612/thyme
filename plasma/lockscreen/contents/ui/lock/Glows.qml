// The two ambient radial glows of the Hearth lock screen (75 s / 95 s drift).
import QtQuick
import QtQuick.Shapes

Item {
    id: glows
    property bool running: true
    property bool secondary: false

    component Glow: Shape {
        id: g
        property color tint
        property real size: 1000
        width: size
        height: size
        preferredRendererType: Shape.CurveRenderer
        ShapePath {
            strokeWidth: -1
            fillGradient: RadialGradient {
                centerX: g.size / 2; centerY: g.size / 2
                centerRadius: g.size / 2
                focalX: centerX; focalY: centerY
                GradientStop { position: 0; color: g.tint }
                GradientStop { position: 1; color: "transparent" }
            }
            PathAngleArc {
                centerX: g.size / 2; centerY: g.size / 2
                radiusX: g.size / 2; radiusY: g.size / 2
                startAngle: 0; sweepAngle: 360
            }
        }
    }

    Glow {
        id: amber
        tint: Theme.glowAmber
        readonly property real baseX: glows.secondary ? 200 : -160
        x: baseX
        y: glows.secondary ? 100 : -180
        SequentialAnimation on x {
            running: glows.running
            loops: Animation.Infinite
            NumberAnimation { from: amber.baseX; to: amber.baseX + 300; duration: Theme.ambientA; easing.type: Easing.InOutSine }
            NumberAnimation { from: amber.baseX + 300; to: amber.baseX; duration: Theme.ambientA; easing.type: Easing.InOutSine }
        }
    }

    Glow {
        visible: !glows.secondary
        tint: Theme.glowSage
        size: 900
        x: 720
        y: 300
        SequentialAnimation on x {
            running: glows.running && !glows.secondary
            loops: Animation.Infinite
            NumberAnimation { from: 720; to: 380; duration: Theme.ambientB; easing.type: Easing.InOutSine }
            NumberAnimation { from: 380; to: 720; duration: Theme.ambientB; easing.type: Easing.InOutSine }
        }
    }
}
