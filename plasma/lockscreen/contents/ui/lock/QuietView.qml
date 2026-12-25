// Lock, night and off: the dim clock plus the next routine step.
import QtQuick

Item {
    id: quiet

    property var snapshot: ({})
    property string clock: "00:00"
    property bool dimmer: false
    property bool shown: true
    property bool reduceMotion: false

    opacity: shown ? (dimmer ? 0.7 : 0.8) : 0
    visible: opacity > 0
    Behavior on opacity {
        NumberAnimation { duration: quiet.reduceMotion ? 0 : Theme.nightFade; easing.type: Easing.InOutSine }
    }

    readonly property var night: snapshot.night || ({})
    readonly property string step: Theme.str(night.next_routine)

    Column {
        x: 480
        y: 300
        spacing: 14

        NumText {
            text: quiet.clock
            numSize: 96
            numWeight: 250
            lineHeight: 0.9
            color: Theme.nightClock
            elide: Text.ElideNone
        }

        Row {
            visible: quiet.step.length > 0
            PlainText {
                id: nextLabel
                text: qsTr("Next: ")
                font.pixelSize: 20
                color: Theme.nightDim
            }
            PlainText {
                width: Math.min(implicitWidth, 420)
                text: Theme.title(quiet.snapshot, quiet.step, "routine")
                font.pixelSize: 20
                color: Theme.nightHi
            }
            NumText {
                visible: Theme.str(quiet.night.next_routine_time).length > 0
                anchors.baseline: nextLabel.baseline
                text: qsTr(" at %1").arg(Theme.str(quiet.night.next_routine_time))
                numSize: 20
                color: Theme.nightDim
            }
        }
    }
}
