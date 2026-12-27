// Thyme lock-screen root. This file is the fallback: it must never fail to load,
// because a broken wallpaper root crashes the greeter. Keep it to QtQuick and
// org.kde.plasma.plasmoid, with no theme, script or font imports. Everything
// else lives behind the Loader, so any error there leaves the gradient and clock.
import QtQuick
import org.kde.plasma.plasmoid

WallpaperItem {
    id: root

    readonly property bool agendaLive: agendaLoader.status === Loader.Ready
                                       && agendaLoader.item !== null
                                       && agendaLoader.item.ready === true

    Rectangle {
        anchors.fill: parent
        gradient: Gradient {
            GradientStop { position: 0.0; color: "#210d22" }
            GradientStop { position: 1.0; color: "#0a030c" }
        }
    }

    Text {
        id: fallbackClock
        anchors.centerIn: parent
        visible: !root.agendaLive
        textFormat: Text.PlainText
        color: "#c7b3a8"
        font.pixelSize: Math.max(48, Math.round(root.height * 0.13))
        font.weight: Font.Light
        text: Qt.formatTime(new Date(), "HH:mm")

        Timer {
            interval: 1000
            running: fallbackClock.visible
            repeat: true
            onTriggered: fallbackClock.text = Qt.formatTime(new Date(), "HH:mm")
        }
    }

    Loader {
        id: agendaLoader
        anchors.fill: parent
        asynchronous: true
        source: "Agenda.qml"
        onLoaded: item.wallpaperRoot = root
    }
}
