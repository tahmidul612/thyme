pragma ComponentBehavior: Bound

import QtQuick

// UI text. Always plain text: titles come from untrusted calendar senders.
Text {
    id: label

    property var tokens
    property real size: 14

    textFormat: Text.PlainText
    color: tokens ? tokens.fg : "#f2eadb"
    font.family: tokens ? tokens.uiFamily : ""
    font.pixelSize: Math.round(size * (tokens ? tokens.s : 1))
    elide: Text.ElideRight
    maximumLineCount: wrapMode === Text.NoWrap ? 1 : 3
    Accessible.role: Accessible.StaticText
    Accessible.name: text
}
