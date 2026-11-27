pragma ComponentBehavior: Bound

import QtQuick
import org.kde.plasma.workspace.dbus as DBus

import "Ids.js" as Ids
import "Util.js" as Util

// The plasmoid's only door to thymed: Agenda1 over the session bus.
// Payloads are JSON strings; a bad payload keeps the last good view.
Item {
    id: client

    property int aheadDays: 3
    property bool wantAhead: true

    readonly property bool running: watcher.registered
    property var day: null
    // now_epoch − the system clock when `day` arrived (see Util.daemonNow).
    property double skewMs: 0
    property var ahead: null
    property string lastError: ""

    signal actionFailed(string member, string message)

    onWantAheadChanged: if (wantAhead) refresh()

    function call(member, args, onReply) {
        DBus.SessionBus.asyncCall({
            service: Ids.SERVICE,
            path: Ids.PATH,
            iface: Ids.IFACE_AGENDA,
            member: member,
            arguments: args
        }, reply => {
            client.lastError = ""
            if (onReply)
                onReply(reply.value)
        }, reply => {
            const msg = reply && reply.error ? String(reply.error.message) : member
            client.lastError = msg
            client.actionFailed(member, msg)
        })
    }

    function refresh() {
        if (!running)
            return
        call("Today", [], value => {
            const v = Util.parsePayload(value)
            if (v) {
                client.skewMs = typeof v.now_epoch === "number" ? v.now_epoch * 1000 - Date.now() : 0
                client.day = v
            }
        })
        if (wantAhead) {
            call("Ahead", [new DBus.uint32(aheadDays)], value => {
                const v = Util.parsePayload(value)
                if (v)
                    client.ahead = v
            })
        }
    }

    function complete(taskId, done) {
        call("Complete", [String(taskId)], ok => done && done(Boolean(ok)))
    }

    function snooze(taskId, preset, done) {
        call("Snooze", [String(taskId), String(preset)], ok => done && done(Boolean(ok)))
    }

    function catchUp(done) {
        call("CatchUp", [], n => done && done(Number(n)))
    }

    function join(eventId) {
        call("Join", [String(eventId)])
    }

    function requestSync() {
        call("Refresh", [])
    }

    DBus.DBusServiceWatcher {
        id: watcher
        busType: DBus.BusType.Session
        watchedService: Ids.SERVICE
        onRegisteredChanged: {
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

    Component.onCompleted: refresh()
}
