// Numerals and times in Bricolage Grotesque, tabular figures. The variable
// font needs its axes set explicitly; `font.weight` alone picks the default.
import QtQuick

PlainText {
    property int numWeight: 400
    property int numSize: 16
    font.pixelSize: numSize
    font.family: Theme.numFamily
    font.features: { "tnum": 1 }
    font.variableAxes: { "wght": numWeight, "opsz": Math.max(12, Math.min(96, numSize)) }
}
