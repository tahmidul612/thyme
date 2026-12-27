// Renders one LockSnapshot for one screen. It is pure: no D-Bus and no timers
// except motion, so tests can feed fixture snapshots straight in.
import QtQuick

Item {
    id: lockView

    property var snapshot: null
    property string view: "today" // "today" | "ahead": this screen's current role
    property string clock: "00:00"
    property int nowMin: 0
    property bool stale: false
    property string moveStyle: "glide" // "glide" | "fade"
    property bool reduceMotion: false
    property real contentOpacity: 1

    readonly property var snap: snapshot || ({})
    // A state this version doesn't know shows the quiet clock, never the day.
    readonly property string state_: ["day", "night", "off", "morning"].indexOf(snap.state) >= 0 ? snap.state : "off"
    readonly property bool quiet: state_ === "night" || state_ === "off"
    readonly property real canvasScale: Math.min(width / Theme.canvasWidth, height / Theme.canvasHeight)

    // Offsets are applied to the content layer, in canvas pixels.
    property real dx: 0
    property real dy: 0

    function drift(x, y) {
        if (reduceMotion) {
            glide.stop()
            fadeMove.stop()
            dx = x
            dy = y
            mover.opacity = 1
        } else if (moveStyle === "fade") {
            fadeMove.toX = x
            fadeMove.toY = y
            fadeMove.restart()
        } else {
            glide.toX = x
            glide.toY = y
            glide.restart()
        }
    }

    ParallelAnimation {
        id: glide
        property real toX: 0
        property real toY: 0
        NumberAnimation { target: lockView; property: "dx"; to: glide.toX; duration: Theme.glide; easing.type: Easing.InOutSine }
        NumberAnimation { target: lockView; property: "dy"; to: glide.toY; duration: Theme.glide; easing.type: Easing.InOutSine }
    }

    SequentialAnimation {
        id: fadeMove
        property real toX: 0
        property real toY: 0
        OpacityAnimator { target: mover; to: 0; duration: Theme.fade / 2; easing.type: Easing.InOutSine }
        PropertyAction { target: lockView; property: "dx"; value: fadeMove.toX }
        PropertyAction { target: lockView; property: "dy"; value: fadeMove.toY }
        OpacityAnimator { target: mover; to: 1; duration: Theme.fade / 2; easing.type: Easing.InOutSine }
    }

    // ── Background: ambient glows, then the night/off dim ──────────────
    Item {
        width: Theme.canvasWidth
        height: Theme.canvasHeight
        anchors.centerIn: parent
        scale: lockView.canvasScale

        Glows {
            anchors.fill: parent
            visible: !(lockView.state_ === "morning" && lockView.view === "ahead")
            running: !lockView.reduceMotion && !lockView.quiet && visible
            secondary: lockView.view === "ahead"
        }
    }

    Rectangle {
        anchors.fill: parent
        color: "black"
        opacity: lockView.state_ === "night" ? 0.55 : (lockView.state_ === "off" ? 0.40 : 0)
        Behavior on opacity {
            NumberAnimation { duration: lockView.reduceMotion ? 0 : Theme.nightFade; easing.type: Easing.InOutSine }
        }
    }

    // ── Content ─────────────────────────────────────────────────
    Item {
        id: content
        width: Theme.canvasWidth
        height: Theme.canvasHeight
        anchors.centerIn: parent
        scale: lockView.canvasScale
        opacity: lockView.contentOpacity

        Behavior on opacity {
            OpacityAnimator { duration: lockView.reduceMotion ? 0 : Theme.promptFade; easing.type: Easing.OutQuint }
        }

        Item {
            id: mover
            width: parent.width
            height: parent.height
            transform: Translate {
                x: lockView.quiet ? lockView.dx * 3 : lockView.dx
                y: lockView.quiet ? lockView.dy * 3 : lockView.dy
            }

            TodayView {
                anchors.fill: parent
                snapshot: lockView.snap
                clock: lockView.clock
                nowMin: lockView.nowMin
                stale: lockView.stale
                shown: lockView.state_ === "day" && lockView.view === "today"
                reduceMotion: lockView.reduceMotion
            }

            AheadView {
                anchors.fill: parent
                snapshot: lockView.snap
                stale: lockView.stale
                shown: (lockView.state_ === "day" || lockView.state_ === "morning") && lockView.view === "ahead"
                dimmed: lockView.state_ === "morning"
                reduceMotion: lockView.reduceMotion
            }

            MorningView {
                anchors.fill: parent
                snapshot: lockView.snap
                clock: lockView.clock
                stale: lockView.stale
                shown: lockView.state_ === "morning" && lockView.view === "today"
                reduceMotion: lockView.reduceMotion
            }

            QuietView {
                anchors.fill: parent
                snapshot: lockView.snap
                clock: lockView.clock
                dimmer: lockView.state_ === "night"
                shown: lockView.quiet && lockView.view === "today"
                reduceMotion: lockView.reduceMotion
            }
        }
    }
}
