pragma ComponentBehavior: Bound

import QtQuick

import "Icons.js" as Icons
import "Phrases.js" as Phrases

// Sync freshness and a manual refresh.
Item {
    id: footer

    property var tokens
    property var sync
    property var actions

    readonly property string label: sync ? Phrases.syncLabel(sync) : i18n("Not synced yet")

    signal failed(string text)

    implicitHeight: Math.round(40 * tokens.s)

    Rectangle {
        y: 0
        width: parent.width
        height: 1
        color: footer.tokens.line
    }
    PText {
        anchors.verticalCenter: parent.verticalCenter
        anchors.verticalCenterOffset: 4
        width: parent.width - refresh.width - 8
        tokens: footer.tokens
        text: footer.label
        size: 12
        color: footer.tokens.fg3
    }
    HButton {
        id: refresh
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        anchors.verticalCenterOffset: 4
        tokens: footer.tokens
        kind: "ghost"
        iconPath: Icons.refresh
        tip: i18n("Sync now")
        onClicked: {
            if (!footer.actions)
                return
            footer.actions.requestSync((result, answered) => {
                if (answered === false)
                    footer.failed(i18n("Thyme didn't answer the sync request."))
            })
        }
    }
}
