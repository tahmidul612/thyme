pragma ComponentBehavior: Bound

import QtQuick

import "Glyphs.js" as Glyphs
import "Icons.js" as Icons
import "Util.js" as Util

// Inline notices above the day: sign-in or keyring problems, a pile-up of
// overdue tasks, and drift alerts. Each pairs its colour with an icon.
Column {
    id: banners

    property var tokens
    property var day

    readonly property var sync: day && day.sync ? day.sync : null
    readonly property bool needsAttention: sync !== null && (sync.state === "needs_signin" || sync.state === "secrets_locked")
    readonly property int overdue: Util.overdueCount(day)
    readonly property var drift: day && day.drift_alerts ? day.drift_alerts : []
    // The desktop card shows only the account notice.
    property bool attentionOnly: false
    property OverdueMover mover: null
    readonly property bool pileUp: !attentionOnly && (overdue >= 3 || mover !== null && (mover.offered || mover.phase !== "idle"))
    readonly property bool hasAny: needsAttention || pileUp || !attentionOnly && drift.length > 0

    spacing: 8

    Banner {
        objectName: "attentionBanner"
        visible: banners.needsAttention
        tone: "chip"
        iconPath: Glyphs.secretsLocked
        text: banners.sync && banners.sync.message
              ? banners.sync.message
              : (banners.sync && banners.sync.state === "secrets_locked"
                 ? i18n("Unlock the keyring so Thyme can sync.")
                 : i18n("An account needs you to sign in again."))
        detail: banners.sync && banners.sync.state === "needs_signin"
                ? i18n("Run `thyme account add <provider>` to sign in again.")
                : i18n("Run `thyme status` for details. Completing tasks may be paused.")
    }

    Banner {
        objectName: "overdueBanner"
        visible: banners.pileUp
        tone: "warn"
        iconPath: Icons.clock
        text: i18np("%1 overdue", "%1 overdue", banners.overdue)
        strong: true
        detail: banners.mover && banners.mover.explanation !== "" ? banners.mover.explanation : i18n("The most urgent are ranked below.")
        mover: banners.mover
    }

    Repeater {
        model: banners.attentionOnly ? [] : banners.drift.slice(0, 2)

        Banner {
            required property var modelData
            tone: "warn"
            iconPath: Icons.clock
            text: i18n("%1 not checked · %2 late", modelData.title, modelData.late)
        }
    }

    component Banner: Rectangle {
        id: banner

        property string tone: "chip"
        property var iconPath
        property string text
        property string detail
        property bool strong: false
        property OverdueMover mover: null

        width: banners.width
        height: Math.max(bannerRow.implicitHeight, moveSlot.height) + 20
        radius: 10
        color: tone === "warn" ? banners.tokens.warnSoft : banners.tokens.chip
        Accessible.role: Accessible.AlertMessage
        Accessible.name: text + (detail ? ". " + detail : "")

        Row {
            id: bannerRow
            x: 12
            y: 10
            width: parent.width - 24
            spacing: 10

            Icon {
                anchors.verticalCenter: parent.verticalCenter
                path: banner.iconPath
                size: 18 * banners.tokens.s
                strokeWidth: 2.2
                color: banner.tone === "warn" ? banners.tokens.warn : banners.tokens.fg2
            }
            Column {
                width: parent.width - 18 * banners.tokens.s - 10 - (moveSlot.item && banner.mover.offered ? moveSlot.width + 10 : 0)
                anchors.verticalCenter: parent.verticalCenter
                PText {
                    width: parent.width
                    wrapMode: Text.Wrap
                    tokens: banners.tokens
                    text: banner.text
                    size: 13.5
                    font.weight: banner.strong ? Font.DemiBold : Font.Normal
                    color: banner.tone === "warn" ? banners.tokens.fg : banners.tokens.fg2
                }
                PText {
                    visible: banner.detail !== ""
                    width: parent.width
                    wrapMode: Text.Wrap
                    tokens: banners.tokens
                    text: banner.detail
                    size: 12
                    color: banners.tokens.fg3
                }
            }
        }

        Loader {
            id: moveSlot
            active: banner.mover !== null
            anchors.right: parent.right
            anchors.rightMargin: 12
            anchors.verticalCenter: parent.verticalCenter
            sourceComponent: MoveOverdueButton {
                tokens: banners.tokens
                mover: banner.mover
            }
        }
    }
}
