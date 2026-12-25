pragma ComponentBehavior: Bound

import QtQuick

// A decorative brand drawing (320×200) in the current face. It takes no space
// when the file can't be shown, so the text around it always stands alone.
Image {
    property var tokens
    property string name

    source: name === "" ? "" : Qt.resolvedUrl("../images/" + name + "-" + tokens.name + ".svg")
    visible: status === Image.Ready
    width: Math.round(192 * tokens.s)
    height: Math.round(120 * tokens.s)
    sourceSize: Qt.size(width, height)
    fillMode: Image.PreserveAspectFit
    Accessible.ignored: true
}
