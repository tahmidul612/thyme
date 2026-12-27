pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Shapes

// A one-colour icon scaled to `size`: a stroked 24×24 path from Icons.js, or a
// filled brand glyph from Glyphs.js. Both are drawn as shapes, so the colour
// needs neither an installed icon nor shader support.
Item {
    id: icon

    property var path: "" // a path string (Icons) or a glyph object (Glyphs)
    property color color: "#f2eadb"
    property real size: 16
    property real strokeWidth: 2

    readonly property bool filled: typeof path === "object" && path !== null
    // The glyphs come in two hand-tuned cuts.
    readonly property int grid: !filled ? 24 : (size < 20 ? 16 : 22)

    implicitWidth: size
    implicitHeight: size
    Accessible.ignored: true

    Shape {
        visible: !icon.filled
        anchors.fill: parent
        preferredRendererType: Shape.CurveRenderer
        transform: Scale { xScale: icon.size / 24; yScale: icon.size / 24 }

        ShapePath {
            strokeColor: icon.color
            strokeWidth: icon.strokeWidth
            fillColor: "transparent"
            capStyle: ShapePath.RoundCap
            joinStyle: ShapePath.RoundJoin
            PathSvg { path: icon.filled ? "" : icon.path }
        }
    }

    Repeater {
        model: icon.filled ? icon.path[icon.grid] : []

        Shape {
            id: part
            required property string modelData
            anchors.fill: parent
            preferredRendererType: Shape.CurveRenderer
            transform: Scale { xScale: icon.size / icon.grid; yScale: icon.size / icon.grid }

            // The glyphs' 1 px lines gain a third, to match the stroked icons.
            ShapePath {
                strokeColor: icon.color
                strokeWidth: 0.33
                joinStyle: ShapePath.RoundJoin
                fillColor: icon.color
                PathSvg { path: part.modelData }
            }
        }
    }
}
