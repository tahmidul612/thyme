pragma ComponentBehavior: Bound

import QtQuick

// Numerals and times: Bricolage Grotesque with tabular figures.
PText {
    property real opticalSize: 14

    font.family: tokens ? tokens.numFamily : ""
    font.features: ({ "tnum": 1 })
    font.variableAxes: ({ "opsz": Math.max(12, Math.min(96, opticalSize)) })
    elide: Text.ElideNone
}
