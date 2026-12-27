// Thyme lock-screen controller, loaded behind the root's Loader.
// It calls ONLY LockView1.Snapshot, takes no input and no focus, writes nothing,
// and reads no files. On any failure it keeps the last good snapshot; with none,
// `ready` stays false and the root's gradient and clock show through.
import QtQuick
import QtQuick.Window
import org.kde.plasma.workspace.dbus as DBus
import "Ids.js" as Ids
import "lock"

Item {
    id: agenda

    // The WallpaperItem (its `configuration` map is read below).
    property var wallpaperRoot: null
    readonly property var config: wallpaperRoot && wallpaperRoot.configuration ? wallpaperRoot.configuration : ({})

    // ── Snapshot ───────────────────────────────────────────────
    property var snapshot: null
    property bool ready: false
    property double lastOkMs: 0
    readonly property int maxSnapshotChars: 16384
    // Replies are numbered, so a late one never replaces a newer snapshot.
    property int asked: 0
    property int answered: 0
    property int failures: 0
    readonly property int retryMs: Math.min(300, 10 * Math.pow(2, Math.min(failures, 6) - 1)) * 1000
    // The daemon's calendar day the snapshot was taken on.
    property int snapshotDay: 0

    function accept(text) {
        if (typeof text !== "string" || text.length === 0 || text.length > maxSnapshotChars)
            return false
        let parsed = null
        try {
            parsed = JSON.parse(text)
        } catch (e) {
            return false
        }
        if (!parsed || parsed.v !== Ids.CONTRACT_VERSION || typeof parsed.state !== "string")
            return false
        snapshot = parsed
        lastOkMs = Date.now()
        // The daemon's clock and zone are the reference (contract: now_epoch,
        // utc_offset_min); without them, fall back to the system clock.
        skewMs = typeof parsed.now_epoch === "number" ? parsed.now_epoch * 1000 - lastOkMs : 0
        offsetMin = typeof parsed.utc_offset_min === "number" ? parsed.utc_offset_min : NaN
        snapshotDay = dayNumber()
        ready = true
        tick()
        return true
    }

    function dayNumber() {
        const t = Date.now() + skewMs
        const offset = isNaN(offsetMin) ? -new Date(t).getTimezoneOffset() : offsetMin
        return Math.floor((t / 60000 + offset) / 1440)
    }

    function fetch() {
        const n = ++asked
        DBus.SessionBus.asyncCall({
            service: Ids.SERVICE,
            path: Ids.PATH,
            iface: Ids.IFACE_LOCK,
            member: "Snapshot",
            arguments: []
        }, reply => {
            if (!agenda || n < agenda.answered) // the screen may be gone by now
                return
            if (agenda.accept(String(reply.value))) {
                agenda.answered = n
                agenda.failures = 0
                retry.stop()
            } else {
                agenda.tryLater()
            }
        }, () => { if (agenda) agenda.tryLater() })
    }

    // No answer or a bad one: ask again after 10 s, 20 s, 40 s … up to 5 min.
    function tryLater() {
        failures++
        retry.interval = retryMs
        retry.restart()
    }

    Timer {
        id: retry
        onTriggered: agenda.fetch()
    }

    // Coalesce bursts of Changed signals into one pull.
    Timer {
        id: debounce
        interval: 250
        onTriggered: agenda.fetch()
    }

    DBus.SignalWatcher {
        busType: DBus.BusType.Session
        service: Ids.SERVICE
        path: Ids.PATH
        iface: Ids.IFACE_LOCK
        function dbusChanged() { debounce.restart() }
    }

    DBus.DBusServiceWatcher {
        busType: DBus.BusType.Session
        watchedService: Ids.SERVICE
        onRegisteredChanged: if (registered) debounce.restart()
    }

    Timer {
        interval: 5 * 60 * 1000
        running: true
        repeat: true
        onTriggered: agenda.fetch()
    }

    // ── Clock (local; the snapshot's `now` goes stale between pulls) ─────
    property string clock: Qt.formatTime(new Date(), "HH:mm")
    // Minutes since local midnight in the daemon's zone.
    property int nowMin: 0
    property double epochS: Date.now() / 1000

    property double skewMs: 0
    property real offsetMin: NaN

    function tick() {
        const t = Date.now() + skewMs
        // A jump means the machine slept: the snapshot may be hours old.
        if (ready && t / 1000 - epochS > 60)
            debounce.restart()
        // Yesterday's day is worse than none: without a fresh snapshot after
        // midnight, fall back to the root's clock.
        if (ready && stale && dayNumber() !== snapshotDay && Date.now() - lastOkMs > 15 * 60 * 1000)
            ready = false
        let min
        if (isNaN(offsetMin)) {
            const d = new Date(t)
            min = d.getHours() * 60 + d.getMinutes()
        } else {
            const wall = Math.floor(t / 60000) + offsetMin
            min = ((wall % 1440) + 1440) % 1440
        }
        nowMin = min
        clock = String(Math.floor(min / 60)).padStart(2, "0") + ":" + String(min % 60).padStart(2, "0")
        epochS = t / 1000
    }

    Timer {
        interval: 1000
        running: true
        repeat: true
        triggeredOnStart: true
        onTriggered: agenda.tick()
    }

    readonly property bool stale: ready && (snapshot.stale === true || epochS * 1000 - skewMs - lastOkMs > 15 * 60 * 1000)

    // ── Layout parameters ──────────────────────────────────────
    readonly property var layoutCfg: snapshot && snapshot.layout ? snapshot.layout : ({})
    readonly property int driftEveryS: {
        const local = Number(config.DriftInterval) || 0
        const remote = Number(layoutCfg.drift_every_s) || 120
        return Math.max(30, Math.min(900, local > 0 ? local : remote))
    }
    readonly property int swapEveryS: Math.max(60, Number(layoutCfg.swap_every_s) || 3600)
    readonly property string moveStyle: {
        const local = String(config.MoveStyle || "")
        if (local === "glide" || local === "fade")
            return local
        return layoutCfg.move_style === "fade" ? "fade" : "glide"
    }
    readonly property bool reduceMotion: layoutCfg.reduce_motion === true

    // ── Screen role: primary shows Today, the others Ahead; they swap each period.
    // In the greeter the attached Screen reports the same output for every
    // instance, so the screen comes from this window's position instead.
    readonly property var win: Window.window
    readonly property real winX: win ? win.x : 0
    readonly property real winY: win ? win.y : 0
    readonly property bool singleScreen: Qt.application.screens.length <= 1
    readonly property string screenName: {
        const all = Qt.application.screens
        for (let i = 0; i < all.length; ++i) {
            const s = all[i]
            if (winX >= s.virtualX && winX < s.virtualX + s.width && winY >= s.virtualY && winY < s.virtualY + s.height)
                return s.name
        }
        return Screen.name
    }
    readonly property real leftmostX: {
        const all = Qt.application.screens
        let x = all.length ? all[0].virtualX : 0
        for (let i = 1; i < all.length; ++i)
            x = Math.min(x, all[i].virtualX)
        return x
    }
    readonly property bool isPrimary: {
        const wanted = String(config.PrimaryOutput || "")
        if (singleScreen)
            return true
        if (wanted.length > 0)
            return screenName === wanted
        return winX === leftmostX
    }
    // Wall-clock phase, so screens agree without talking to each other.
    readonly property int phase: Math.floor(epochS / swapEveryS) % 2
    readonly property string view: (isPrimary === (phase === 0)) ? "today" : "ahead"

    // ── Drift: a ±40 px set, never repeating the last three ─────────────
    property var recent: [0]

    function nextOffset() {
        const all = Theme.driftOffsets
        const pool = []
        for (let i = 0; i < all.length; ++i)
            if (recent.indexOf(i) < 0)
                pool.push(i)
        const pick = pool[Math.floor(Math.random() * pool.length)]
        recent = recent.concat([pick]).slice(-3)
        return all[pick]
    }

    Timer {
        interval: agenda.driftEveryS * 1000
        running: agenda.ready
        repeat: true
        onTriggered: {
            const o = agenda.nextOffset()
            lockView.drift(o[0], o[1])
        }
    }

    // ── Prompt fade: find the lock UI's `uiVisible` flag, read-only ───────
    property var promptHolder: null
    property int promptTries: 0
    readonly property bool promptFadeOn: config.PromptFade !== false
    readonly property bool promptUp: promptFadeOn && promptHolder !== null && promptHolder.uiVisible === true

    function findPrompt(item, depth) {
        if (!item || depth > 12)
            return null
        if (item !== agenda && item.uiVisible !== undefined)
            return item
        const kids = item.children || []
        for (let i = 0; i < kids.length; ++i) {
            const r = findPrompt(kids[i], depth + 1)
            if (r)
                return r
        }
        return null
    }

    Timer {
        interval: 1000
        repeat: true
        running: agenda.promptFadeOn && agenda.promptHolder === null && agenda.promptTries < 60
        onTriggered: {
            agenda.promptTries++
            let top = agenda.wallpaperRoot
            while (top && top.parent)
                top = top.parent
            agenda.promptHolder = agenda.findPrompt(top, 0)
        }
    }

    LockView {
        id: lockView
        anchors.fill: parent
        snapshot: agenda.snapshot
        view: agenda.view
        clock: agenda.clock
        nowMin: agenda.nowMin
        stale: agenda.stale
        moveStyle: agenda.moveStyle
        reduceMotion: agenda.reduceMotion
        contentOpacity: agenda.promptUp ? 0 : 1
        visible: agenda.ready
    }

    Component.onCompleted: fetch()
}
