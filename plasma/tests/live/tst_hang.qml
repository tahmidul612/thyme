// A daemon that keeps its bus name but never answers. The D-Bus call gives up
// after 25 s, so this lives apart from the other live tests and runs beside them.
import QtQuick
import QtTest
import org.kde.plasma.workspace.dbus as DBus

import "../../build/io.github.tahmidul612.thyme.clock/contents/ui"
import "../../build/io.github.tahmidul612.thyme.lock/contents/ui" as Lock
import "../../build/io.github.tahmidul612.thyme.clock/contents/ui/Ids.js" as Ids

TestCase {
    id: tc
    name: "Hang"
    when: windowShown

    Component { id: clientC; AgendaClient {} }
    Component { id: lockC; Lock.Agenda { width: 1440; height: 810 } }

    function test_silent_daemon() {
        const c = createTemporaryObject(clientC, tc)
        const lock = createTemporaryObject(lockC, tc)
        tryVerify(() => c.day !== null && lock.ready, 10000)
        let set = false
        DBus.SessionBus.asyncCall({ service: Ids.SERVICE, path: Ids.PATH, iface: Ids.SERVICE + ".Mock1", member: "Fault", arguments: ["hang"] },
                                  () => { set = true }, () => {})
        tryVerify(() => set, 5000, "needs the mock")
        let told = null
        c.refresh()
        lock.fetch()
        c.complete("t1", (ok, answered) => { told = [ok, answered] })
        tryCompare(c, "problem", "silent", 40000)
        compare(c.day.sync.state, "silent")
        verify(c.day.ranked.length > 0, "the last good day stays")
        tryVerify(() => told !== null, 5000, "the action reports back")
        compare(told[0], false)
        compare(told[1], false)
        tryVerify(() => lock.failures > 0, 5000)
        verify(lock.ready)
    }
}
