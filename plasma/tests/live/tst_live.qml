// The real D-Bus clients (AgendaClient, the lock's Agenda) against a daemon on
// a private bus: the mock, which can misbehave on request, or `thymed --demo`.
// Run through plasma/tests/live/run.sh.
import QtQuick
import QtTest
import org.kde.plasma.workspace.dbus as DBus

import "../../build/io.github.tahmidul612.thyme.clock/contents/ui"
import "../../build/io.github.tahmidul612.thyme.lock/contents/ui" as Lock
import "../../build/io.github.tahmidul612.thyme.clock/contents/ui/Ids.js" as Ids
import "../plasmoid/FixtureTokens.js" as F

TestCase {
    id: tc

    name: "Live"
    when: windowShown
    visible: true
    width: 900
    height: 1000

    function i18n(s, ...a) { return F.fill(s, a) }
    function i18np(s, p, n, ...a) { return F.fill(n === 1 ? s : p, [n].concat(a)) }

    readonly property var tk: {
        const t = F.tokens(Theme.walnut)
        t.exitDelay = 100
        t.exit = 100
        return t
    }
    property bool mock: false

    Component { id: clientC; AgendaClient {} }
    Component {
        id: moverC
        OverdueMover {
            property string said: ""
            onFinished: (text, complete) => said = text
        }
    }
    Component { id: lockC; Lock.Agenda { width: 1440; height: 810 } }
    Component {
        id: popupC
        PopupView {
            required property var client
            width: 780
            height: implicitHeight
            tokens: tc.tk
            day: client.day
            actions: client
            running: client.running
            problem: client.problem
        }
    }

    function mockCall(member, args) {
        const answer = { done: false, ok: false }
        DBus.SessionBus.asyncCall({ service: Ids.SERVICE, path: Ids.PATH, iface: Ids.SERVICE + ".Mock1", member: member, arguments: args },
                                  () => { answer.ok = true; answer.done = true }, () => { answer.done = true })
        tryVerify(() => answer.done, 5000, "Mock1." + member + " answered")
        return answer.ok
    }

    function initTestCase() {
        const c = createTemporaryObject(clientC, tc)
        tryVerify(() => c.running, 10000, "a daemon is on the bus")
        mock = mockCall("Fault", ["none"])
    }

    function init() {
        failOnWarning(/TypeError|ReferenceError|Unable to assign/)
        if (mock)
            mockCall("Fault", ["none"])
    }

    function ready() {
        const c = createTemporaryObject(clientC, tc)
        tryVerify(() => c.day !== null && c.ahead !== null, 5000, "first payloads")
        compare(c.problem, "")
        return c
    }

    function shownText(item, out) {
        out = out || []
        if (!item || item.visible === false)
            return out
        if (typeof item.text === "string" && item.text.length)
            out.push(item.text)
        for (let i = 0; i < item.children.length; ++i)
            shownText(item.children[i], out)
        return out
    }

    function test_views_load() {
        const c = ready()
        const p = createTemporaryObject(popupC, tc, { client: c })
        verify(p.hasDay)
        const lock = createTemporaryObject(lockC, tc)
        tryVerify(() => lock.ready, 5000, "the lock screen gets its snapshot")
    }

    function test_silent_sync_age() {
        const c = ready()
        const p = createTemporaryObject(popupC, tc, { client: c })
        c.lastSync = { state: "ok", updated_min_ago: null, message: null }
        c.lastOkMs = Date.now() - 125000
        c.trouble("silent")
        compare(c.day.sync.updated_min_ago, null)
        verify(shownText(p).some(t => String(t).indexOf("Not answering") >= 0))
        verify(!shownText(p).some(t => String(t).indexOf("updated just now") >= 0))
        c.lastSync = { state: "ok", updated_min_ago: 0, message: null }
        c.trouble("silent")
        compare(c.day.sync.updated_min_ago, 2)
    }

    function test_bad_payloads_keep_the_last_day_data() {
        return ["malformed", "truncated", "empty", "null", "error"].map(f => ({ tag: f }))
    }
    function test_bad_payloads_keep_the_last_day(data) {
        if (!mock)
            skip("needs the mock")
        const c = ready()
        const p = createTemporaryObject(popupC, tc, { client: c })
        const lock = createTemporaryObject(lockC, tc)
        tryVerify(() => lock.ready, 5000)
        const titles = c.day.ranked.map(t => t.title).join("|")
        mockCall("Fault", [data.tag])
        c.refresh()
        lock.fetch()
        tryVerify(() => c.problem !== "", 5000, "the client notices")
        compare(c.day.ranked.map(t => t.title).join("|"), titles, "the last good day stays")
        verify(shownText(p).some(t => t.indexOf("Not answering") >= 0), "and says it isn't live")
        tryVerify(() => lock.failures > 0, 5000)
        verify(lock.ready && lock.snapshot.ranked.length > 0, "the lock screen keeps its snapshot")
        mockCall("Fault", ["none"])
        c.refresh()
        tryCompare(c, "problem", "", 5000, "and recovers")
        compare(c.day.sync.state, "ok")
    }

    function test_bad_first_payload_is_not_an_empty_day() {
        if (!mock)
            skip("needs the mock")
        mockCall("Fault", ["truncated"])
        const c = createTemporaryObject(clientC, tc)
        const p = createTemporaryObject(popupC, tc, { client: c })
        tryCompare(c, "problem", "unreadable", 5000)
        const shown = shownText(p)
        verify(shown.indexOf("Nothing left today") < 0, "no claim about the day: " + shown)
        verify(findChild(p, "notRunning").visible)
    }

    function test_wrong_types_are_contained() {
        if (!mock)
            skip("needs the mock")
        mockCall("Fault", ["wrongtypes"])
        const c = createTemporaryObject(clientC, tc)
        const p = createTemporaryObject(popupC, tc, { client: c })
        const lock = createTemporaryObject(lockC, tc)
        tryVerify(() => c.day !== null && lock.ready, 5000)
        compare(c.day.timeline.length, 1)
        compare(c.day.timeline[0].title, "Survivor")
        compare(c.day.ranked.length, 1)
        verify(shownText(p).indexOf("Survivor") >= 0)
        for (const state of ["day", "morning", "night", "off"]) {
            lock.snapshot = Object.assign({}, lock.snapshot, { state: state })
            wait(20)
        }
    }

    // A reply that arrives after a newer one is dropped.
    function test_late_reply_does_not_win() {
        if (!mock)
            skip("needs the mock")
        const c = ready()
        mockCall("Fault", ["late"])
        c.refresh() // answered in 1.5 s
        const late = c.asked
        wait(100)
        mockCall("Fault", ["none"])
        c.refresh()
        tryVerify(() => c.dayAt > late, 3000)
        const kept = c.day
        wait(1800)
        verify(c.day === kept, "the late payload was ignored")
    }

    function test_restart_mid_session() {
        if (!mock)
            skip("needs the mock")
        const c = ready()
        const p = createTemporaryObject(popupC, tc, { client: c })
        const lock = createTemporaryObject(lockC, tc)
        tryVerify(() => lock.ready, 5000)
        mockCall("Restart", [700])
        tryVerify(() => !c.running, 3000)
        verify(findChild(p, "notRunning").visible)
        verify(lock.ready, "the lock screen keeps its view")
        tryVerify(() => c.running && c.problem === "" && c.day.generation === 1, 5000, "the new daemon's payload is accepted")
        verify(p.hasDay)
    }

    function test_failed_action_is_told_and_undone_data() {
        return [{ tag: "refuse", says: "Couldn't complete" }, { tag: "error", says: "didn't answer" }]
    }
    function test_failed_action_is_told_and_undone(data) {
        if (!mock)
            skip("needs the mock")
        const c = ready()
        const p = createTemporaryObject(popupC, tc, { client: c })
        waitForRendering(p)
        mockCall("Fault", [data.tag])
        const id = c.day.ranked[0].task_id
        mouseClick(findChild(findChild(p, "taskRow-" + id), "check"))
        const notice = findChild(p, "notice")
        tryVerify(() => notice.visible, 5000, "the failure is shown")
        verify(notice.text.indexOf(data.says) >= 0, notice.text)
        tryVerify(() => {
            const row = findChild(p, "taskRow-" + id)
            return row !== null && row.opacity === 1 && !row.done
        }, 3000, "the row is back")
    }

    function test_move_overdue_data() {
        return [
            { tag: "none", says: "Moved 5 tasks to today.", left: 0 },
            { tag: "partial", says: "Moved 3 of 5 tasks", left: 2 },
            { tag: "refuse", says: "No moves could be confirmed", left: 5 },
            { tag: "error", says: "stopped answering", left: 5 }
        ]
    }
    function test_move_overdue(data) {
        if (!mock)
            skip("needs the mock")
        mockCall("Restart", [100]) // a fresh day
        wait(400)
        const c = ready()
        if (c.day.overdue_movable === 0)
            skip("a daemon without MoveOverdue")
        compare(c.day.overdue_movable, 5)
        const m = createTemporaryObject(moverC, tc, { actions: c })
        m.movable = Qt.binding(() => c.day.overdue_movable)
        mockCall("Fault", [data.tag])
        m.press()
        wait(m.minConfirmMs + 50)
        m.press()
        tryVerify(() => m.said !== "", 5000)
        verify(m.said.indexOf(data.says) >= 0, m.said)
        mockCall("Fault", ["none"])
        c.refresh()
        tryVerify(() => c.day.overdue_movable === data.left, 5000)
    }

    // The real daemon moves what it said it would.
    function test_move_overdue_for_real() {
        if (mock)
            skip("for the real daemon")
        const c = ready()
        const wanted = c.day.overdue_movable
        verify(wanted > 0, "the demo data has overdue tasks")
        const m = createTemporaryObject(moverC, tc, { actions: c, movable: wanted })
        m.press()
        wait(m.minConfirmMs + 50)
        m.press()
        tryVerify(() => m.said !== "", 5000)
        verify(m.said.indexOf("Moved " + wanted + " task") === 0, m.said)
        tryVerify(() => c.day.overdue_movable === 0, 5000)
    }

    function test_complete_round_trip() {
        const c = ready()
        const p = createTemporaryObject(popupC, tc, { client: c })
        waitForRendering(p)
        const id = c.day.ranked[0].task_id
        mouseClick(findChild(findChild(p, "taskRow-" + id), "check"))
        tryVerify(() => !c.day.ranked.some(t => t.task_id === id), 5000, "the daemon dropped it")
        tryVerify(() => findChild(p, "taskRow-" + id) === null, 3000)
        verify(!findChild(p, "notice").visible)
    }
}
