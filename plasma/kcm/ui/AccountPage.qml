pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kcmutils as KCMUtils
import org.kde.kirigami as Kirigami
import org.kde.kquickcontrols as KQuickControls

KCMUtils.SimpleKCM {
    id: page

    required property string accountId

    readonly property var account: kcm.accounts.find(a => a.id === accountId) ?? null
    readonly property var listing: kcm.calendars[accountId] ?? {}
    readonly property bool hasCalendars: account?.kind === "caldav"

    title: account?.name ?? ""

    function change(key: string, value: var): void {
        kcm.setAccount(accountId, key, value);
    }

    function leaveIfGone(): void {
        if (!account && kcm.ready)
            kcm.pop();
    }

    // Not while the account is off, and not before that is saved: the daemon
    // has no connection to ask yet.
    function listCalendars(): void {
        if (hasCalendars && !account.disabled && !kcm.needsSave && listing.loading === undefined)
            kcm.loadCalendars(accountId);
    }

    // Removed from the file while the page was open. Not at once: the account
    // is also missing for a moment while the page is being made.
    onAccountChanged: Qt.callLater(leaveIfGone)
    Component.onCompleted: if (hasCalendars && !account.disabled) {
        kcm.loadCalendars(accountId);
    }

    Connections {
        target: kcm

        function onNeedsSaveChanged(): void {
            Qt.callLater(page.listCalendars);
        }
    }

    ColumnLayout {
        enabled: !kcm.readOnly
        spacing: Kirigami.Units.largeSpacing

        AccountText {
            id: words
        }

        Kirigami.FormLayout {
            Layout.fillWidth: true

            QQC2.Label {
                Kirigami.FormData.label: i18nc("@label", "Account:")
                text: page.account ? words.kind(page.account) + " · " + words.state(page.account) : ""
                textFormat: Text.PlainText
            }
            QQC2.TextField {
                id: nameField

                readonly property string saved: page.account?.name ?? ""

                Kirigami.FormData.label: i18nc("@label:textbox", "Name:")
                maximumLength: 200
                // Not a binding: this field may hold a name that can't be saved,
                // or nothing while a new one is typed.
                onSavedChanged: if (text.trim() !== saved && (text.length > 0 || !activeFocus)) {
                    text = saved;
                }
                Component.onCompleted: text = saved
                onTextEdited: if (text.trim().length > 0) {
                    page.change("name", text.trim());
                } else {
                    kcm.resetAccount(page.accountId, "name");
                }
                onEditingFinished: text = saved
            }
            RowLayout {
                Kirigami.FormData.label: i18nc("@label", "Colour:")
                visible: page.account?.kind !== "todoist"
                spacing: Kirigami.Units.smallSpacing

                KQuickControls.ColorButton {
                    color: page.account?.calendar_color ?? "transparent"
                    showAlphaChannel: false
                    dialogTitle: i18nc("@title:window", "Calendar colour")
                    onAccepted: color => page.change("calendar_color", color.toString().toLowerCase())
                }
                QQC2.Button {
                    text: i18nc("@action:button no colour of its own", "Remove Colour")
                    visible: !!page.account?.calendar_color
                    onClicked: page.change("calendar_color", null)
                }
            }
            QQC2.CheckBox {
                Kirigami.FormData.label: i18nc("@label", "Use:")
                text: i18nc("@option:check", "Sync this account")
                checked: !(page.account?.disabled ?? false)
                onToggled: page.change("disabled", !checked)
            }
            QQC2.CheckBox {
                id: onLock

                text: i18nc("@option:check", "Show on the lock screen")
                checked: !(page.account?.lock_hidden ?? false)
                onToggled: page.change("lock_hidden", !checked)
            }
            Note {
                visible: page.hasCalendars && onLock.checked
                text: i18n("You can choose for each calendar below. Shared calendars start hidden.")
            }
        }

        Kirigami.Heading {
            level: 3
            visible: page.hasCalendars
            text: i18nc("@title:group", "Calendars")
        }
        RowLayout {
            visible: page.hasCalendars && (page.listing.loading ?? false) && !(page.listing.calendars?.length > 0)
            spacing: Kirigami.Units.smallSpacing

            QQC2.BusyIndicator {
                running: parent.visible
            }
            QQC2.Label {
                text: i18n("Asking the server…")
            }
        }
        Kirigami.InlineMessage {
            Layout.fillWidth: true
            visible: page.hasCalendars && (page.listing.error ?? "").length > 0
            type: Kirigami.MessageType.Information
            text: page.listing.error ?? ""
            actions: Kirigami.Action {
                icon.name: "view-refresh"
                text: i18nc("@action:button", "Try Again")
                onTriggered: kcm.loadCalendars(page.accountId)
            }
        }
        QQC2.Label {
            visible: page.hasCalendars && page.listing.loading === undefined
            text: i18n("Turn the account on and apply to see its calendars.")
            color: Kirigami.Theme.disabledTextColor
        }

        GridLayout {
            id: grid

            readonly property var list: page.listing.calendars ?? []

            visible: page.hasCalendars && list.length > 0
            columns: 1
            rowSpacing: Kirigami.Units.smallSpacing

            Repeater {
                model: grid.list.length

                CalendarRow {
                    required property int index

                    Layout.fillWidth: true
                    calendar: grid.list[index] ?? {}
                    accountHidden: page.account?.lock_hidden ?? false
                    onEdited: (key, value) => kcm.setCalendar(page.accountId, calendar.id, key, value)
                }
            }
        }

        Kirigami.Separator {
            Layout.fillWidth: true
            Layout.topMargin: Kirigami.Units.largeSpacing
        }
        QQC2.Label {
            Layout.fillWidth: true
            text: i18n("To sign in again or change the token, address or password, remove the account and add it again:")
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
        }
        CommandLine {
            Layout.fillWidth: true
            command: "thyme account remove " + page.accountId
        }
    }
}
