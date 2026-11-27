import QtQuick
import QtTest

import "../../build/io.github.OWNER.thyme.clock/contents/ui"
import "../../build/io.github.OWNER.thyme.clock/contents/ui/Util.js" as Util
import "FixtureTokens.js" as F

// Every plasmoid view renders the contract fixtures without a single QML
// warning; the actions reach the D-Bus client with the right arguments.
// Run: plasma/tests/plasmoid/run.sh
TestCase {
    id: tc

    name: "PlasmoidViews"
    when: windowShown
    visible: true
    width: 1600
    height: 1000

    function i18n(s, ...a) { return F.fill(s, a) }
    function i18nc(c, s, ...a) { return F.fill(s, a) }
    function i18np(s, p, n, ...a) { return F.fill(n === 1 ? s : p, [n].concat(a)) }

    readonly property url fix: Qt.resolvedUrl("../../dev/fixtures/")
    readonly property var dayFixture: F.load(fix + "today.json")
    readonly property var aheadFixture: F.load(fix + "ahead.json")
    readonly property date lunchSoon: new Date(2026, 10, 27, 13, 42)

    function clone(v) {
        return JSON.parse(JSON.stringify(v))
    }

    function tokensFor(face) {
        const t = F.tokens(face === "paper" ? Theme.paper : Theme.walnut)
        t.exitDelay = 0
        t.exit = 10
        return t
    }

    // A stand-in for AgendaClient that records calls and answers at once.
    function fakeActions(ok) {
        const calls = []
        return {
            calls: calls,
            complete: (id, done) => { calls.push(["Complete", id]); done(ok) },
            snooze: (id, preset, done) => { calls.push(["Snooze", id, preset]); done(ok) },
            catchUp: done => { calls.push(["CatchUp"]); if (done) done(1) },
            join: id => { calls.push(["Join", id]) },
            requestSync: () => { calls.push(["Refresh"]) }
        }
    }

    Component { id: popupC; PopupView { width: 780; height: implicitHeight } }
    Component { id: deskC; DesktopView { width: 500 } }
    Component { id: hC; CompactHorizontal { height: 28; width: implicitWidth } }
    Component { id: vC; CompactVertical { width: 56; height: 420 } }
    Component { id: tipC; ToolTipView {} }

    function init() {
        failOnWarning(/.*/)
    }

    function findAll(item, name, out) {
        out = out || []
        if (!item)
            return out
        if (item.objectName === name)
            out.push(item)
        for (const k of (item.children || []))
            findAll(k, name, out)
        return out
    }

    function make(c, props) {
        const o = createTemporaryObject(c, tc, props)
        verify(o, "view created")
        waitForRendering(o)
        return o
    }

    function test_popup_data() {
        return [{ tag: "walnut", face: "walnut" }, { tag: "paper", face: "paper" }]
    }
    function test_popup(data) {
        const p = make(popupC, { tokens: tokensFor(data.face), day: clone(dayFixture), now: lunchSoon })
        for (const t of dayFixture.ranked)
            verify(findChild(p, "taskRow-" + t.task_id), "row for " + t.task_id)
        verify(!findChild(p, "notRunning").visible)
        verify(!findChild(p, "emptyDay").visible)
        verify(!findChild(p, "attentionBanner").visible)
    }

    function test_popup_empty_day() {
        const d = clone(dayFixture)
        d.ranked = []
        d.timeline = []
        d.next = null
        d.folded = 0
        const p = make(popupC, { tokens: tokensFor("walnut"), day: d, now: lunchSoon })
        verify(findChild(p, "emptyDay").visible)
    }

    function test_popup_without_month_field() {
        const d = clone(dayFixture)
        delete d.month
        make(popupC, { tokens: tokensFor("walnut"), day: d, now: lunchSoon })
    }

    function test_popup_before_first_payload() {
        make(popupC, { tokens: tokensFor("walnut"), day: null, now: lunchSoon })
    }

    function test_not_running() {
        const p = make(popupC, { tokens: tokensFor("walnut"), day: null, running: false })
        verify(findChild(p, "notRunning").visible)
        const d = make(deskC, { tokens: tokensFor("paper"), running: false })
        verify(findChild(d, "notRunning").visible)
    }

    function test_sync_states_data() {
        return [
            { tag: "stale", chip: true, banner: false },
            { tag: "offline", chip: true, banner: false },
            { tag: "needs_signin", chip: false, banner: true },
            { tag: "secrets_locked", chip: false, banner: true }
        ]
    }
    function test_sync_states(data) {
        const d = clone(dayFixture)
        d.sync = { state: data.tag, updated_min_ago: 42, message: null }
        const p = make(popupC, { tokens: tokensFor("walnut"), day: d, now: lunchSoon })
        compare(findChild(p, "syncChip").visible, data.chip)
        compare(findChild(p, "attentionBanner").visible, data.banner)
    }

    function test_complete_calls_daemon() {
        const acts = fakeActions(true)
        const p = make(popupC, { tokens: tokensFor("walnut"), day: clone(dayFixture), now: lunchSoon, actions: acts })
        const row = findChild(p, "taskRow-t1")
        mouseClick(findChild(row, "check"))
        compare(acts.calls[0][0], "Complete")
        compare(acts.calls[0][1], "t1")
        tryVerify(() => findChild(p, "taskRow-t1") === null, 2000, "the row leaves")
    }

    function test_complete_failure_restores_row() {
        const acts = fakeActions(false)
        const p = make(popupC, { tokens: tokensFor("walnut"), day: clone(dayFixture), now: lunchSoon, actions: acts })
        const row = findChild(p, "taskRow-t2")
        mouseClick(findChild(row, "check"))
        compare(row.done, false)
        wait(50)
        verify(findChild(p, "taskRow-t2") !== null)
    }

    function test_snooze_calls_daemon() {
        const acts = fakeActions(true)
        const p = make(popupC, { tokens: tokensFor("paper"), day: clone(dayFixture), now: lunchSoon, actions: acts })
        const row = findChild(p, "taskRow-t3")
        mouseClick(findChild(row, "snooze"))
        const chip = findChild(row, "snooze-tomorrow")
        tryVerify(() => chip.visible)
        waitForRendering(p)
        mouseClick(chip)
        compare(JSON.stringify(acts.calls[0]), JSON.stringify(["Snooze", "t3", "tomorrow"]))
    }

    function test_join_shows_within_ten_minutes() {
        const d = clone(dayFixture)
        d.next.joinable = true
        const soon = make(popupC, { tokens: tokensFor("walnut"), day: d, now: new Date(2026, 10, 27, 13, 52) })
        compare(findAll(soon, "join").filter(j => j.visible).length, 1)
        const early = make(popupC, { tokens: tokensFor("walnut"), day: clone(d), now: new Date(2026, 10, 27, 13, 30) })
        compare(findAll(early, "join").filter(j => j.visible).length, 0)
    }

    function test_join_on_any_joinable_event() {
        const d = clone(dayFixture)
        d.next.joinable = false
        // 1:1 with Priya at 15:30 carries its own `joinable`; it is not `next`.
        d.timeline = d.timeline.map(t => Object.assign({}, t, { joinable: t.id === "e4" }))
        const soon = make(popupC, { tokens: tokensFor("walnut"), day: d, now: new Date(2026, 10, 27, 15, 24) })
        compare(findAll(soon, "join").filter(j => j.visible).length, 1)
        const early = make(popupC, { tokens: tokensFor("walnut"), day: clone(d), now: new Date(2026, 10, 27, 15, 10) })
        compare(findAll(early, "join").filter(j => j.visible).length, 0)
        const over = make(popupC, { tokens: tokensFor("walnut"), day: clone(d), now: new Date(2026, 10, 27, 16, 40) })
        compare(findAll(over, "join").filter(j => j.visible).length, 0)
    }

    function test_short_back_to_back_blocks_do_not_overlap() {
        const d = clone(dayFixture)
        d.timeline = [
            { id: "a", kind: "task", title: "Order a birthday card", start: "10:30", end: "10:40", color: "#e3966a", past: false },
            { id: "b", kind: "suggested", title: "Call a friend", start: "10:40", end: "10:55", color: "#ea8b60", past: false },
            { id: "c", kind: "event", title: "Dentist check-up", start: "11:00", end: "11:15", color: "#669ca9", past: false }
        ]
        const p = make(popupC, { tokens: tokensFor("walnut"), day: d, now: lunchSoon })
        const blocks = findAll(p, "timelineBlock")
        compare(blocks.length, 3)
        const rects = blocks.map(b => b.mapToItem(p, 0, 0, b.width, b.height))
        for (let i = 0; i < rects.length; ++i) {
            verify(rects[i].height >= 18, "block " + i + " keeps its minimum height")
            for (let j = i + 1; j < rects.length; ++j) {
                const a = rects[i], b = rects[j]
                const overlap = a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
                verify(!overlap, "blocks " + i + " and " + j + " intersect")
            }
        }
    }

    function test_desktop() {
        const acts = fakeActions(true)
        const v = make(deskC, { tokens: tokensFor("walnut"), day: clone(dayFixture), ahead: clone(aheadFixture), now: lunchSoon, actions: acts })
        verify(v.implicitHeight > 400)
        compare(v.days.length, 3)
        verify(v.lightAhead)
    }

    function test_desktop_late_payload() {
        const v = make(deskC, { tokens: tokensFor("walnut"), day: null, ahead: null, running: false, now: lunchSoon })
        const before = v.implicitHeight
        v.running = true
        v.day = clone(dayFixture)
        v.ahead = clone(aheadFixture)
        waitForRendering(v)
        tryVerify(() => v.implicitHeight > before + 300, 2000, "the card grows to fit the week and days")
    }

    function test_compact_horizontal_pill() {
        const h = make(hC, { tokens: tokensFor("walnut"), day: clone(dayFixture), now: lunchSoon })
        compare(h.pill, "event")
        compare(h.inMin, 18)
        h.phase = 1
        compare(h.pill, "task")
        const later = make(hC, { tokens: tokensFor("walnut"), day: clone(dayFixture), now: new Date(2026, 10, 27, 12, 0) })
        compare(later.pill, "task")
        const idle = make(hC, { tokens: tokensFor("walnut"), day: null, running: false })
        compare(idle.pill, "")
    }

    function test_compact_horizontal_progress() {
        const h = make(hC, { tokens: tokensFor("walnut"), day: clone(dayFixture), now: new Date(2026, 10, 27, 14, 30) })
        compare(h.pill, "event")
        fuzzyCompare(h.progress, 0.5, 0.02)
    }

    function test_compact_vertical() {
        const v = make(vC, { tokens: tokensFor("walnut"), day: clone(dayFixture), now: lunchSoon })
        compare(v.taskCount, dayFixture.ranked.length + dayFixture.folded)
        verify(v.anyOverdue)
        verify(v.segments.length > 0)
    }

    function test_tooltip() {
        const t = make(tipC, { tokens: tokensFor("paper"), day: clone(dayFixture), now: lunchSoon })
        compare(t.inMin, 18)
        compare(t.overdue, 2)
    }

    function test_util_lanes() {
        const out = Util.layoutLanes([{ s: 900, e: 945 }, { s: 930, e: 990 }, { s: 1000, e: 1030 }])
        compare(out[0].lanes, 2)
        compare(out[1].lane, 1)
        compare(out[2].lanes, 1)
    }

    function test_util_month_grid() {
        const cells = Util.monthGrid(2026, 10)
        compare(cells.length, 42)
        compare(cells[0].iso, "2026-10-26")
        compare(cells[6].day, 1)
        compare(Util.isoWeek(new Date(2026, 10, 27)), 48)
    }

    function test_util_payload() {
        compare(Util.parsePayload("{oops"), null)
        compare(Util.parsePayload("{\"v\":2}"), null)
        compare(Util.parsePayload("{\"v\":1,\"a\":3}").a, 3)
    }
}
