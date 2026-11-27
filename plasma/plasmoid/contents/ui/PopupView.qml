pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts

import "Icons.js" as Icons
import "Util.js" as Util

// The panel popup: Today with actions. Left, the timeline; right, the mini
// month and the ranked tasks; below, sync freshness.
Item {
    id: popup

    property var tokens
    property var day
    property date now: new Date()
    property var actions
    property bool running: true

    signal configureRequested()

    readonly property var allDay: day && day.all_day ? day.all_day : []
    readonly property bool stale: day && day.sync && (day.sync.state === "offline" || day.sync.state === "stale")

    implicitWidth: 780
    implicitHeight: layout.implicitHeight + 38

    Rectangle {
        anchors.fill: parent
        color: popup.tokens.surface
        radius: 0
    }

    NotRunning {
        visible: !popup.running
        anchors.centerIn: parent
        width: Math.min(parent.width - 48, 460)
        tokens: popup.tokens
    }

    ColumnLayout {
        id: layout
        visible: popup.running
        x: 24
        y: 22
        width: popup.width - 48
        spacing: 0

        // Header: clock, date, the all-day chip, offline chip, settings.
        RowLayout {
            Layout.fillWidth: true
            spacing: 14

            Num {
                tokens: popup.tokens
                text: Util.hhmm(popup.now)
                size: 40
                opticalSize: 40
                font.weight: Font.Light
            }
            PText {
                Layout.alignment: Qt.AlignBaseline
                tokens: popup.tokens
                text: popup.day ? Qt.formatDate(Util.parseDate(popup.day.date), "dddd d MMMM") : Qt.formatDate(popup.now, "dddd d MMMM")
                size: 15
                font.weight: Font.DemiBold
            }
            Repeater {
                model: popup.allDay.slice(0, 1)
                Rectangle {
                    id: allDayChip
                    required property var modelData
                    readonly property string label: modelData.title + (modelData.detail ? " · " + modelData.detail : "")
                    Layout.alignment: Qt.AlignVCenter
                    Layout.maximumWidth: 240
                    implicitWidth: chipRow.implicitWidth + 20
                    implicitHeight: 24
                    radius: 12
                    color: popup.tokens.chip
                    Accessible.role: Accessible.StaticText
                    Accessible.name: label

                    Row {
                        id: chipRow
                        anchors.centerIn: parent
                        width: Math.min(implicitWidth, 220)
                        spacing: 6
                        Rectangle {
                            anchors.verticalCenter: parent.verticalCenter
                            width: 7
                            height: 7
                            radius: 3.5
                            color: allDayChip.modelData.calendar_color || popup.tokens.calHome
                        }
                        PText {
                            anchors.verticalCenter: parent.verticalCenter
                            width: Math.min(implicitWidth, 207)
                            tokens: popup.tokens
                            text: allDayChip.label
                            size: 12.5
                            color: popup.tokens.fg2
                        }
                    }
                }
            }
            SyncChip {
                Layout.alignment: Qt.AlignVCenter
                tokens: popup.tokens
                sync: popup.day ? popup.day.sync : null
            }
            Item { Layout.fillWidth: true }
            HButton {
                Layout.alignment: Qt.AlignVCenter
                tokens: popup.tokens
                kind: "ghost"
                iconPath: Icons.settings
                tip: i18n("Configure Thyme")
                onClicked: popup.configureRequested()
            }
        }

        StatusBanners {
            Layout.fillWidth: true
            Layout.topMargin: visible && implicitHeight > 0 ? 14 : 0
            visible: implicitHeight > 0
            tokens: popup.tokens
            day: popup.day
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.topMargin: 16
            spacing: 28

            TodayTimeline {
                Layout.fillWidth: true
                Layout.preferredHeight: 504
                Layout.alignment: Qt.AlignTop
                opacity: popup.stale ? 0.8 : 1
                tokens: popup.tokens
                day: popup.day
                now: popup.now
                actions: popup.actions
            }

            ColumnLayout {
                Layout.preferredWidth: 300
                Layout.maximumWidth: 300
                Layout.alignment: Qt.AlignTop
                spacing: 14

                MiniMonth {
                    Layout.fillWidth: true
                    tokens: popup.tokens
                    todayIso: popup.day ? popup.day.date : Util.isoDate(popup.now)
                    busy: popup.day && popup.day.month && popup.day.month.busy ? popup.day.month.busy : []
                }
                TaskList {
                    Layout.fillWidth: true
                    tokens: popup.tokens
                    day: popup.day
                    actions: popup.actions
                }
            }
        }

        SyncFooter {
            Layout.fillWidth: true
            Layout.topMargin: 10
            tokens: popup.tokens
            sync: popup.day ? popup.day.sync : null
            actions: popup.actions
        }
    }
}
