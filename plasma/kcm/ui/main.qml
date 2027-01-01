import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kcmutils as KCMUtils
import org.kde.kirigami as Kirigami

// Four groups of settings. Everything goes through `kcm` (thymesettings.h),
// which asks the daemon; this page keeps no settings of its own.
KCMUtils.SimpleKCM {
    id: root

    readonly property list<string> sources: ["AccountsGroup.qml", "LockScreenGroup.qml", "NotificationsGroup.qml", "RankingGroup.qml"]

    implicitWidth: Kirigami.Units.gridUnit * 38
    implicitHeight: Kirigami.Units.gridUnit * 32

    header: ColumnLayout {
        spacing: 0

        Kirigami.InlineMessage {
            Layout.fillWidth: true
            position: Kirigami.InlineMessage.Position.Header
            type: Kirigami.MessageType.Warning
            visible: kcm.ready && kcm.message.length > 0
            text: kcm.message.replace(/&/g, "&amp;").replace(/</g, "&lt;")
        }

        QQC2.TabBar {
            id: tabs

            Layout.fillWidth: true
            enabled: kcm.ready

            QQC2.TabButton {
                text: i18nc("@title:tab", "Accounts and Calendars")
            }
            QQC2.TabButton {
                text: i18nc("@title:tab", "Lock Screen")
            }
            QQC2.TabButton {
                text: i18nc("@title:tab", "Notifications")
            }
            QQC2.TabButton {
                text: i18nc("@title:tab", "Ranking and Routine")
            }
        }
    }

    Item {
        implicitHeight: Math.max(group.implicitHeight, kcm.ready ? 0 : root.flickable.height - Kirigami.Units.gridUnit * 2)

        Loader {
            id: group

            anchors {
                left: parent.left
                right: parent.right
                top: parent.top
            }
            active: kcm.ready
            // A file with a mistake can be looked at but not changed.
            enabled: !kcm.readOnly
            source: Qt.resolvedUrl(root.sources[tabs.currentIndex])
        }

        Kirigami.LoadingPlaceholder {
            anchors.centerIn: parent
            visible: kcm.loading
        }

        ColumnLayout {
            anchors.centerIn: parent
            width: Math.min(parent.width - Kirigami.Units.gridUnit * 2, Kirigami.Units.gridUnit * 28)
            visible: !kcm.ready && !kcm.loading
            spacing: Kirigami.Units.largeSpacing

            Kirigami.PlaceholderMessage {
                Layout.fillWidth: true
                icon.name: kcm.running ? "dialog-warning" : "media-playback-stopped"
                text: kcm.running ? i18n("The settings can't be shown") : i18n("Thyme isn't running")
                explanation: kcm.running ? kcm.message : i18n("Start its background service with this command:")
            }
            CommandLine {
                Layout.fillWidth: true
                visible: !kcm.running
                command: "systemctl --user start thymed"
            }
            QQC2.Button {
                Layout.alignment: Qt.AlignHCenter
                icon.name: "view-refresh"
                text: i18nc("@action:button", "Try Again")
                onClicked: kcm.load()
            }
        }
    }
}
