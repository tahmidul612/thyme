pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

ColumnLayout {
    id: group

    spacing: Kirigami.Units.largeSpacing

    AccountText {
        id: words
    }

    Kirigami.PlaceholderMessage {
        Layout.fillWidth: true
        Layout.topMargin: Kirigami.Units.gridUnit
        Layout.bottomMargin: Kirigami.Units.gridUnit
        visible: kcm.accounts.length === 0
        icon.name: "view-calendar-day"
        text: i18n("No accounts yet")
        explanation: i18n("Add one with a command below.")
    }

    Repeater {
        model: kcm.accounts.length

        QQC2.ItemDelegate {
            id: row

            required property int index
            readonly property var account: kcm.accounts[index] ?? {}

            Layout.fillWidth: true
            text: account.name ?? ""
            Accessible.description: words.describe(account)
            onClicked: kcm.push("AccountPage.qml", {accountId: account.id})

            contentItem: RowLayout {
                spacing: Kirigami.Units.largeSpacing

                Kirigami.Icon {
                    visible: row.account.kind === "todoist"
                    implicitWidth: Kirigami.Units.iconSizes.small
                    implicitHeight: implicitWidth
                    source: "view-task-symbolic"
                }
                Rectangle {
                    visible: row.account.kind !== "todoist"
                    implicitWidth: Kirigami.Units.iconSizes.small
                    implicitHeight: implicitWidth
                    radius: width / 2
                    color: row.account.calendar_color ?? "transparent"
                    border.color: Kirigami.Theme.disabledTextColor
                    border.width: row.account.calendar_color ? 0 : 1
                }
                ColumnLayout {
                    spacing: 0

                    QQC2.Label {
                        Layout.fillWidth: true
                        text: row.account.name ?? ""
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                    }
                    QQC2.Label {
                        Layout.fillWidth: true
                        text: words.describe(row.account)
                        textFormat: Text.PlainText
                        font: Kirigami.Theme.smallFont
                        color: words.needsUser(row.account) ? Kirigami.Theme.neutralTextColor : Kirigami.Theme.disabledTextColor
                        elide: Text.ElideRight
                    }
                }
                Kirigami.Icon {
                    implicitWidth: Kirigami.Units.iconSizes.small
                    implicitHeight: implicitWidth
                    source: row.mirrored ? "go-next-symbolic-rtl" : "go-next-symbolic"
                }
            }
        }
    }

    Kirigami.Heading {
        Layout.topMargin: Kirigami.Units.largeSpacing
        level: 3
        text: i18nc("@title:group", "Add an account")
    }
    QQC2.Label {
        Layout.fillWidth: true
        text: i18n("Run one of these commands in a terminal. It asks for the token, address or password there and puts it straight into your keyring, so it never passes through this page.")
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
    }
    GridLayout {
        Layout.fillWidth: true
        columns: 2
        columnSpacing: Kirigami.Units.largeSpacing

        QQC2.Label {
            text: "Todoist"
        }
        CommandLine {
            Layout.fillWidth: true
            command: "thyme account add todoist"
        }
        QQC2.Label {
            text: i18nc("a calendar known by its web address", "Calendar address")
        }
        CommandLine {
            Layout.fillWidth: true
            command: "thyme account add ics \"Family\""
        }
        QQC2.Label {
            text: i18nc("CalDAV is a kind of calendar server", "CalDAV server")
        }
        CommandLine {
            Layout.fillWidth: true
            command: "thyme account add caldav \"Cloud\" --url https://cloud.example.com/remote.php/dav/ --username you"
        }
    }
    Note {
        Layout.maximumWidth: -1
        text: i18n("For Google Calendar, use the calendar's secret address in iCal format. New accounts appear here when you open this page again.")
    }
}
