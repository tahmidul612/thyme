pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.plasmoid

import "Util.js" as Util

// Bootstrap: one D-Bus client, the per-instance token set, and the choice of
// representation by form factor (horizontal or vertical panel, or desktop).
PlasmoidItem {
    id: root

    readonly property bool vertical: Plasmoid.formFactor === PlasmaCore.Types.Vertical
    readonly property bool onDesktop: Plasmoid.location === PlasmaCore.Types.Floating
                                      || Plasmoid.formFactor === PlasmaCore.Types.Planar
    readonly property var cfg: Plasmoid.configuration

    property date now: new Date()

    readonly property bool darkScheme: Kirigami.Theme.backgroundColor.hslLightness < 0.5
    readonly property var face: {
        if (cfg.face === "paper")
            return Theme.paper
        if (cfg.face === "scheme")
            return darkScheme ? Theme.walnut : Theme.paper
        return Theme.walnut
    }
    readonly property real motionFactor: cfg.reduceMotion ? 0 : Kirigami.Units.longDuration / 200
    readonly property var tokens: {
        const t = Object.assign({}, face)
        if (cfg.followAccent) {
            const hi = Kirigami.Theme.highlightColor
            t.accent = String(hi)
            t.accentInk = Util.luminance(String(Qt.rgba(hi.r, hi.g, hi.b, 1))) > 0.3 ? "#21110a" : "#faf5ea"
            t.accentSoft = String(Qt.alpha(hi, face.name === "paper" ? 0.12 : 0.16))
        }
        t.uiFamily = cfg.uiFont || Kirigami.Theme.defaultFont.family
        t.numFamily = cfg.clockFont || (bricolage.status === FontLoader.Ready ? bricolage.name : t.uiFamily)
        t.s = Math.max(0.75, Kirigami.Theme.defaultFont.pointSize / 10)
        const m = Theme.motion
        t.quick = m.quick * motionFactor
        t.standard = m.standard * motionFactor
        t.slow = m.slow * motionFactor
        t.exit = m.exit * motionFactor
        t.exitDelay = motionFactor > 0 ? m.exitDelay : 0
        t.breathe = motionFactor > 0 ? m.breathe : 0
        t.pillEvery = m.pillEvery
        return t
    }

    FontLoader {
        id: bricolage
        source: "../fonts/BricolageGrotesque.ttf"
    }

    AgendaClient {
        id: client
        wantAhead: root.onDesktop
    }

    // The clock ticks locally on the daemon's clock and zone (Util.daemonNow).
    Timer {
        interval: 1000
        running: true
        repeat: true
        triggeredOnStart: true
        onTriggered: {
            const d = Util.daemonNow(client.day, client.skewMs)
            if (d.getMinutes() !== root.now.getMinutes() || d.getHours() !== root.now.getHours())
                root.now = d
        }
    }

    Plasmoid.backgroundHints: root.onDesktop ? PlasmaCore.Types.NoBackground : PlasmaCore.Types.DefaultBackground
    preferredRepresentation: root.onDesktop ? fullRepresentation : compactRepresentation
    switchWidth: Kirigami.Units.gridUnit * 30
    switchHeight: Kirigami.Units.gridUnit * 20

    toolTipItem: Rectangle {
        implicitWidth: Math.max(280, tipView.implicitWidth)
        implicitHeight: tipView.implicitHeight
        color: root.tokens.surface
        radius: 6

        ToolTipView {
            id: tipView
            tokens: root.tokens
            day: client.day
            now: root.now
            running: client.running
        }
    }

    compactRepresentation: MouseArea {
        id: compactArea

        readonly property Item view: compactLoader.item as Item

        Layout.minimumWidth: root.vertical || !view ? -1 : view.implicitWidth
        Layout.preferredWidth: root.vertical || !view ? -1 : view.implicitWidth
        Layout.minimumHeight: root.vertical ? 120 : -1
        hoverEnabled: true
        acceptedButtons: Qt.LeftButton
        onClicked: root.expanded = !root.expanded

        Rectangle {
            anchors.fill: parent
            anchors.margins: 2
            radius: 8
            color: Kirigami.Theme.textColor
            opacity: root.expanded ? 0.12 : (compactArea.containsMouse ? 0.07 : 0)
        }

        // Created once placed in the panel window (see fullRepresentation).
        Loader {
            id: compactLoader
            anchors.fill: parent
            active: compactArea.Window.window !== null
            sourceComponent: root.vertical ? verticalComponent : horizontalComponent
        }

        Component {
            id: horizontalComponent
            CompactHorizontal {
                tokens: root.tokens
                day: client.day
                now: root.now
                running: client.running
                showDate: root.cfg.showDate
                showPill: root.cfg.showPill
                panelFg: Kirigami.Theme.textColor
                panelFg2: Qt.alpha(Kirigami.Theme.textColor, 0.72)
            }
        }
        Component {
            id: verticalComponent
            CompactVertical {
                tokens: root.tokens
                day: client.day
                now: root.now
                running: client.running
                showRail: root.cfg.showRail
                showCount: root.cfg.showCount
                panelFg: Kirigami.Theme.textColor
                railTrack: Qt.alpha(Kirigami.Theme.textColor, 0.16)
            }
        }
    }

    fullRepresentation: Item {
        id: full

        // Build the view only once this item sits in its final window: items
        // created earlier keep a stale polish request and their positioners
        // never lay out again (seen under plasmawindowed, Plasma 6.8).
        readonly property bool placed: Window.window !== null
        readonly property Item view: viewLoader.item as Item

        Layout.preferredWidth: view ? view.implicitWidth + (root.onDesktop ? 24 : 0) : 500
        Layout.preferredHeight: view ? view.implicitHeight + (root.onDesktop ? 36 : 0) : 300
        Layout.minimumWidth: root.onDesktop ? 380 : 620
        Layout.minimumHeight: root.onDesktop ? 200 : 420

        Loader {
            id: viewLoader
            active: full.placed
            x: root.onDesktop ? 12 : 0
            y: root.onDesktop ? 14 : 0
            width: parent.width - (root.onDesktop ? 24 : 0)
            height: root.onDesktop ? (full.view ? full.view.implicitHeight : 0) : parent.height
            sourceComponent: root.onDesktop ? deskComponent : popupComponent
        }

        Component {
            id: popupComponent
            PopupView {
                tokens: root.tokens
                day: client.day
                now: root.now
                actions: client
                running: client.running
                onConfigureRequested: Plasmoid.internalAction("configure").trigger()
            }
        }

        Component {
            id: deskComponent
            DesktopView {
                tokens: root.tokens
                day: client.day
                ahead: client.ahead
                now: root.now
                actions: client
                running: client.running
            }
        }
    }

    onExpandedChanged: if (root.expanded) client.refresh()
}
