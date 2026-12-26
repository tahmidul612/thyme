pragma ComponentBehavior: Bound

import QtQuick
import org.kde.plasma.workspace.dbus as DBus

import "Ids.js" as Ids
import "Util.js" as Util

// The plasmoid's only door to thymed: Agenda1 over the session bus.
// Payloads are JSON strings; a bad payload or a silent daemon keeps the last
// good view, marks its age, and retries.
Item {
    id: client

    property int aheadDays: 3
    property bool wantAhead: true

    readonly property bool running: watcher.registered
    property var day: null
    // now_epoch − the system clock when `day` arrived (see Util.daemonNow).
    property double skewMs: 0
    property var ahead: null
    // "" | "silent" (no or failed answer) | "unreadable" (not a v1 view).
    property string problem: ""

    // The newest request answered so far: a late reply never replaces a newer one.
    property int asked: 0
    property int dayAt: 0
    property int aheadAt: 0
    // Bumped when the daemon comes or goes, so replies from the old one are dropped.
    property int session: 0
    property int failures: 0
    property var lastSync: null
    property double lastOkMs: 0

    onWantAheadChanged: if (wantAhead) refresh()

    // `onReply(value, current)` or `onError(current)`; `current` is false when the
    // daemon has gone or been replaced since. Neither runs once the widget is gone.
    function call(member, args, onReply, onError) {
        const from = session
        DBus.SessionBus.asyncCall({
            service: Ids.SERVICE,
            path: Ids.PATH,
            iface: Ids.IFACE_AGENDA,
            member: member,
            arguments: args
        }, reply => {
            if (client && onReply)
                onReply(reply.value, from === client.session)
        }, () => {
            if (client && onError)
                onError(from === client.session)
        })
    }

    function refresh() {
        if (!running)
            return
        const n = ++asked
        call("Today", [], (value, current) => {
            if (current && n > client.dayAt)
                client.acceptDay(value, n)
        }, current => {
            if (current && n > client.dayAt)
                client.trouble("silent")
        })
        if (wantAhead) {
            call("Ahead", [new DBus.uint32(aheadDays)], (value, current) => {
                const v = current && n > client.aheadAt ? Util.normalizeAhead(Util.parsePayload(value)) : null
                if (v) {
                    client.aheadAt = n
                    client.ahead = v
                }
            })
        }
    }

    function acceptDay(text, n) {
        const v = Util.normalizeDay(Util.parsePayload(text))
        if (!v) {
            trouble("unreadable")
            return false
        }
        dayAt = n
        skewMs = typeof v.now_epoch === "number" ? v.now_epoch * 1000 - Date.now() : 0
        lastSync = v.sync
        lastOkMs = Date.now()
        failures = 0
        problem = ""
        retry.stop()
        day = v
        return true
    }

    // Keep the last good day, but say that it is no longer live.
    function trouble(what) {
        problem = what
        failures++
        retry.interval = Math.min(60, 5 * Math.pow(2, failures - 1)) * 1000
        retry.restart()
        if (day) {
            const before = lastSync ? lastSync.updated_min_ago : null
            const since = Math.floor((Date.now() - lastOkMs) / 60000)
            day = Object.assign({}, day, { sync: { state: "silent", updated_min_ago: before === null || before === undefined ? null : before + since, message: null } })
        }
    }

    // Every action calls `done(result, answered)`: `answered` is false when the
    // daemon gave no usable reply, so the action may or may not have happened.
    // `timedOut` tells a daemon that is still at it from one that has gone:
    // calls are given up after 25 s, which this D-Bus module can't change.
    function act(member, args, done) {
        const started = Date.now()
        call(member, args, value => { if (done) done(value, true, false) }, current => {
            if (done)
                done(false, false, current && client.running && Date.now() - started > 20000)
            client.refresh()
        })
    }

    function complete(taskId, done) {
        act("Complete", [String(taskId)], done)
    }

    function snooze(taskId, preset, done) {
        act("Snooze", [String(taskId), String(preset)], done)
    }

    function catchUp(done) {
        act("CatchUp", [], done)
    }

    function moveOverdue(done) {
        act("MoveOverdue", [], done)
    }

    function join(eventId, done) {
        act("Join", [String(eventId)], done)
    }

    function requestSync(done) {
        act("Refresh", [], done)
    }

    DBus.DBusServiceWatcher {
        id: watcher
        busType: DBus.BusType.Session
        watchedService: Ids.SERVICE
        onRegisteredChanged: {
            client.session++
            client.problem = ""
            client.failures = 0
            retry.stop()
            if (registered)
                client.refresh()
        }
    }

    DBus.SignalWatcher {
        busType: DBus.BusType.Session
        service: Ids.SERVICE
        path: Ids.PATH
        iface: Ids.IFACE_AGENDA

        function dbusChanged(generation) {
            client.refresh()
        }
    }

    // Changed fires only on real changes, so poll for countdown-independent freshness.
    Timer {
        interval: 60 * 1000
        running: client.running
        repeat: true
        onTriggered: client.refresh()
    }

    // After trouble, ask again sooner: 5 s, 10 s, 20 s … up to the normal poll.
    Timer {
        id: retry
        onTriggered: client.refresh()
    }

    Component.onCompleted: refresh()
}
