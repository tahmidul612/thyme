pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Shapes

// A stroked 24×24 SVG path (the mockups' icon set), scaled to `size`.
Item {
    id: icon

    property string path
    property color color: "#f2eadb"
    property real size: 16
    property real strokeWidth: 2

    implicitWidth: size
    implicitHeight: size
    Accessible.ignored: true

    Shape {
        anchors.fill: parent
        preferredRendererType: Shape.CurveRenderer
        transform: Scale { xScale: icon.size / 24; yScale: icon.size / 24 }

        ShapePath {
            strokeColor: icon.color
            strokeWidth: icon.strokeWidth
            fillColor: "transparent"
            capStyle: ShapePath.RoundCap
            joinStyle: ShapePath.RoundJoin
            PathSvg { path: icon.path }
        }
    }
}
