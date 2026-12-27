// Lock, morning: the briefing, shown after a scheduled `lockscreen on --at`.
pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: morning

    property var snapshot: ({})
    property string clock: "00:00"
    property bool stale: false
    property bool shown: true
    property bool reduceMotion: false

    opacity: shown ? 1 : 0
    visible: opacity > 0
    Behavior on opacity {
        NumberAnimation { duration: morning.reduceMotion ? 0 : Theme.fade; easing.type: Easing.InOutSine }
    }

    readonly property var brief: snapshot.morning || ({})

    Column {
        x: 80
        y: 70
        width: Theme.canvasWidth - 160 - 520 - 60
        spacing: 0

        PlainText {
            width: parent.width
            text: [Theme.str(morning.brief.greeting) || qsTr("Good morning"), Theme.str(morning.snapshot.date_label)]
                  .filter(s => s.length > 0).join(" · ")
            font.pixelSize: 22
            color: Theme.fg3
        }
        NumText {
            topPadding: 10
            text: morning.clock
            numSize: 150
            numWeight: 250
            lineHeight: 0.85
            elide: Text.ElideNone
        }
        PlainText {
            visible: morning.stale
            topPadding: 14
            text: qsTr("Not synced recently")
            font.pixelSize: 16
            color: Theme.fg3
        }
        Item { width: 1; height: 30 }
        Repeater {
            // Briefing lines quote titles, so they hide with `titles: false`.
            model: !Theme.showTitles(morning.snapshot) ? [] : Theme.list(morning.brief.lines, 4)
            delegate: PlainText {
                required property var modelData
                width: parent.width
                text: Theme.str(modelData)
                font.pixelSize: 26
                lineHeight: 1.45
                wrapMode: Text.Wrap
                maximumLineCount: 2
                color: Theme.fg2
            }
        }
    }

    Column {
        x: Theme.canvasWidth - 80 - 520
        y: 70
        width: 520
        spacing: 0

        PlainText {
            text: qsTr("TODAY’S TOP 3")
            font.pixelSize: 14
            font.weight: Font.DemiBold
            font.letterSpacing: 1.7
            color: Theme.fg3
        }
        Item { width: 1; height: 12 }
        PlainText {
            visible: Theme.list(morning.brief.top3, 3).length === 0
            text: qsTr("Nothing ranked for today")
            font.pixelSize: 17
            color: Theme.fg3
        }
        Repeater {
            model: Theme.list(morning.brief.top3, 3)
            // Items are {title, detail}; bare strings (older daemons) still work.
            delegate: RankRow {
                required property var modelData
                required property int index
                readonly property bool rich: modelData !== null && typeof modelData === "object"
                width: parent.width
                rank: String(index + 1).padStart(2, "0")
                title: Theme.title(morning.snapshot, rich ? modelData.title : modelData, "task")
                reason: rich && Theme.showTitles(morning.snapshot) ? Theme.str(modelData.detail) : ""
                first: index === 0
                titleSize: 20
                reasonSize: 16
            }
        }
    }
}
