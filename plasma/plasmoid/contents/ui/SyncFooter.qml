pragma ComponentBehavior: Bound

import QtQuick

import "Icons.js" as Icons

// Sync freshness and a manual refresh.
Item {
    id: footer

    property var tokens
    property var sync
    property var actions

    readonly property string label: {
        if (!sync)
            return i18n("Waiting for the first sync")
        const ago = sync.updated_min_ago
        const fresh = ago === null || ago === undefined ? "" : (ago < 1 ? i18n("Updated just now") : i18np("Updated %1 min ago", "Updated %1 min ago", ago))
        switch (sync.state) {
        case "stale": return fresh + " · " + i18n("stale")
        case "offline": return i18n("Offline") + (fresh ? " · " + fresh.toLowerCase() : "")
        case "secrets_locked": return i18n("Keyring locked") + (fresh ? " · " + fresh.toLowerCase() : "")
        case "needs_signin": return i18n("Sign-in needed") + (fresh ? " · " + fresh.toLowerCase() : "")
        default: return fresh
        }
    }

    implicitHeight: 40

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
        onClicked: if (footer.actions) footer.actions.requestSync()
    }
}
