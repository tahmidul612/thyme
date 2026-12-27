pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts

import "Glyphs.js" as Glyphs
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
    property string problem: "" // AgendaClient.problem

    signal configureRequested()

    readonly property var allDay: day && day.all_day ? day.all_day : []
    readonly property bool stale: !!day && !!day.sync && ["offline", "stale", "silent"].indexOf(day.sync.state) >= 0
    readonly property bool hasDay: running && !!day
    readonly property real unit: tokens.s

    implicitWidth: Math.round(780 * unit)
    implicitHeight: Math.max(hasDay ? layout.implicitHeight + 38 : 0, 420)

    Rectangle {
        anchors.fill: parent
        color: popup.tokens.surface
        radius: 0
    }

    NotRunning {
        visible: !popup.hasDay
        mode: !popup.running ? "stopped" : (popup.problem || "waiting")
        illustrated: true
        anchors.centerIn: parent
        width: Math.min(parent.width - 48, 460 * popup.unit)
        tokens: popup.tokens
    }

    OverdueMover {
        id: overdueMover
        actions: popup.actions
        overdue: Util.overdueCount(popup.day)
        movable: popup.day && popup.day.overdue_movable ? popup.day.overdue_movable : 0
        onFinished: (text, complete) => notice.show(text, complete)
    }

    // Scrolls when the screen is shorter than the day; a control that takes the
    // keyboard focus is scrolled into view.
    Flickable {
        id: scroller
        objectName: "scroller"
        anchors.fill: parent
        visible: popup.hasDay
        contentHeight: layout.implicitHeight + 38
        interactive: contentHeight > height
        boundsBehavior: Flickable.StopAtBounds
        clip: interactive

        QQC2.ScrollBar.vertical: QQC2.ScrollBar {
            policy: scroller.interactive ? QQC2.ScrollBar.AlwaysOn : QQC2.ScrollBar.AlwaysOff
        }

        function reveal(item) {
            if (!item || !interactive)
                return
            let p = item
            while (p && p !== contentItem)
                p = p.parent
            if (!p)
                return
            const y = item.mapToItem(contentItem, 0, 0).y
            if (y - 12 < contentY)
                contentY = Math.max(0, y - 12)
            else if (y + item.height + 12 > contentY + height)
                contentY = Math.min(contentHeight - height, y + item.height + 12 - height)
        }

        readonly property Item focused: Window.activeFocusItem
        onFocusedChanged: reveal(focused)

        ColumnLayout {
            id: layout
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
                    weight: Font.Light
                }
                PText {
                    Layout.alignment: Qt.AlignVCenter
                    tokens: popup.tokens
                    text: Qt.formatDate((popup.day && Util.parseDate(popup.day.date)) || popup.now, "dddd d MMMM")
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
                        // The chip gives way first when the header is short of room.
                        Layout.fillWidth: true
                        Layout.minimumWidth: 48
                        Layout.preferredWidth: implicitWidth
                        Layout.maximumWidth: Math.min(implicitWidth, 280 * popup.unit)
                        implicitWidth: Math.ceil(chipLabel.implicitWidth) + 34
                        implicitHeight: Math.round(24 * popup.unit)
                        radius: height / 2
                        color: popup.tokens.chip
                        Accessible.role: Accessible.StaticText
                        Accessible.name: label

                        Row {
                            x: 10
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: 6
                            Rectangle {
                                anchors.verticalCenter: parent.verticalCenter
                                width: 7
                                height: 7
                                radius: 3.5
                                color: allDayChip.modelData.calendar_color || popup.tokens.calHome
                            }
                            PText {
                                id: chipLabel
                                anchors.verticalCenter: parent.verticalCenter
                                width: allDayChip.width - 33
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
                    iconPath: Glyphs.settings
                    tip: i18n("Configure Thyme")
                    onClicked: popup.configureRequested()
                }
            }

            Notice {
                id: notice
                Layout.fillWidth: true
                Layout.topMargin: 14
                tokens: popup.tokens
            }

            StatusBanners {
                Layout.fillWidth: true
                Layout.topMargin: 14
                visible: hasAny
                tokens: popup.tokens
                day: popup.day
                mover: overdueMover
            }

            RowLayout {
                Layout.fillWidth: true
                Layout.topMargin: 16
                spacing: 28

                TodayTimeline {
                    Layout.fillWidth: true
                    // As tall as the column beside it, so no space is wasted.
                    Layout.preferredHeight: Math.max(504 * popup.unit, side.implicitHeight)
                    Layout.alignment: Qt.AlignTop
                    stale: popup.stale
                    onFailed: text => notice.show(text)
                    tokens: popup.tokens
                    day: popup.day
                    now: popup.now
                    actions: popup.actions
                }

                ColumnLayout {
                    id: side
                    Layout.preferredWidth: 300 * popup.unit
                    Layout.maximumWidth: 300 * popup.unit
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
                        onFailed: text => notice.show(text)
                    }
                }
            }

            SyncFooter {
                Layout.fillWidth: true
                Layout.topMargin: 10
                tokens: popup.tokens
                sync: popup.day ? popup.day.sync : null
                actions: popup.actions
                onFailed: text => notice.show(text)
            }
        }
    }
}
