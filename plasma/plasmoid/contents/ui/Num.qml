pragma ComponentBehavior: Bound

import QtQuick

// Numerals and times: Bricolage Grotesque with tabular figures. The variable
// font's weight and optical-size axes follow `weight` and `opticalSize`.
PText {
    property int weight: Font.Normal
    property real opticalSize: 14

    font.family: tokens ? tokens.numFamily : ""
    font.weight: weight
    font.features: ({ "tnum": 1 })
    font.variableAxes: ({ "opsz": Math.max(12, Math.min(96, opticalSize)), "wght": weight })
    elide: Text.ElideNone
}
