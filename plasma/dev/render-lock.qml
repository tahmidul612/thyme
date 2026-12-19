// Dev tool: render the lock views from fixtures to PNG images, no bus needed.
//   plasma/stage.sh && QML_XHR_ALLOW_FILE_READ=1 QT_QPA_PLATFORM=offscreen \
//     /usr/lib/qt6/bin/qml plasma/dev/render-lock.qml -- [WIDTHxHEIGHT] OUT_DIR
// Writes lock-<fixture>-<today|ahead>.png at 1440 × 810, or at the given size
// (for example 2560x1440, the greeter's real scale).
import QtQuick
import QtQuick.Window
import "../build/io.github.tahmidul612.thyme.lock/contents/ui/lock"

Window {
    id: win
    readonly property var args: Qt.application.arguments
    readonly property var size: /^\d+x\d+$/.test(args[args.length - 2]) ? args[args.length - 2].split("x").map(Number) : [1440, 810]
    width: size[0]
    height: size[1]
    visible: true
    color: Theme.bgBottom

    readonly property string outDir: args[args.length - 1]
    readonly property var jobs: [
        ["lock-day", "today", "13:42", 822], ["lock-day", "ahead", "13:42", 822],
        ["lock-night", "today", "22:04", 1324], ["lock-off", "today", "23:10", 1390],
        ["lock-morning", "today", "07:30", 450], ["lock-morning", "ahead", "07:30", 450],
        ["lock-notitles", "today", "13:42", 822], ["lock-notitles", "ahead", "13:42", 822]
    ]
    property int job: 0

    function load(name) {
        const xhr = new XMLHttpRequest()
        xhr.open("GET", Qt.resolvedUrl("fixtures/" + name + ".json"), false)
        xhr.send()
        return JSON.parse(xhr.responseText)
    }

    Rectangle {
        anchors.fill: parent
        gradient: Gradient {
            GradientStop { position: 0; color: Theme.bgTop }
            GradientStop { position: 1; color: Theme.bgBottom }
        }
    }

    LockView {
        id: view
        anchors.fill: parent
        reduceMotion: true
    }

    function run() {
        if (job >= jobs.length) {
            Qt.quit()
            return
        }
        const j = jobs[job]
        view.snapshot = load(j[0])
        view.view = j[1]
        view.clock = j[2]
        view.nowMin = j[3]
        shot.restart()
    }

    Timer {
        id: shot
        interval: 400
        onTriggered: {
            const j = win.jobs[win.job]
            win.contentItem.grabToImage(r => {
                r.saveToFile(win.outDir + "/" + j[0] + "-" + j[1] + ".png")
                win.job++
                win.run()
            })
        }
    }

    Component.onCompleted: run()
}
