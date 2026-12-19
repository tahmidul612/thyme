// The only text element the lock screen uses. Event titles come from untrusted
// senders, so text is always plain: no rich text, no links, no input.
import QtQuick

Text {
    textFormat: Text.PlainText
    // Pinned: any attempt to change the format is undone.
    onTextFormatChanged: if (textFormat !== Text.PlainText) textFormat = Text.PlainText
    color: Theme.fg
    elide: Text.ElideRight
    maximumLineCount: 3
    wrapMode: Text.NoWrap
    font.pixelSize: 16
    Accessible.ignored: true
}
