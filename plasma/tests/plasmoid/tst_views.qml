import QtQuick
import QtTest

import "../../build/io.github.tahmidul612.thyme.clock/contents/ui"
import "../../build/io.github.tahmidul612.thyme.clock/contents/ui/Util.js" as Util
import "../../build/io.github.tahmidul612.thyme.clock/contents/ui/Glyphs.js" as Glyphs
import "../../dev/Scenarios.js" as Sc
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
            moveOverdue: done => { calls.push(["MoveOverdue"]); done(ok ? 5 : 0, true, false) },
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
    Component { id: timelineBlockC; TimelineBlock { width: 200; height: 80 } }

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

    function textsOf(item, out) {
        out = out || []
        if (!item || item.visible === false)
            return out
        if (typeof item.text === "string" && item.text.length)
            out.push(item.text)
        for (let i = 0; i < item.children.length; ++i)
            textsOf(item.children[i], out)
        return out
    }

    // Pass-1 H5: "24:00" is the end of the day.
    function test_util_minutes_accepts_24_00() {
        compare(Util.minutes("24:00"), 1440)
        verify(isNaN(Util.minutes("24:01")))
        verify(isNaN(Util.minutes("25:00")))
    }

    // Pass-1 H4: the countdown comes from in_min, correct across midnight.
    function test_next_in_across_midnight() {
        const payload = { now: "23:50" }
        compare(Util.nextIn({ start: "00:10", in_min: 20 }, payload, new Date(2026, 10, 28, 0, 5)), 5)
        compare(Util.nextIn({ start: "09:00", in_min: 550, day_label: "Tomorrow" }, payload, new Date(2026, 10, 27, 23, 55)), 545)
        compare(Util.nextIn({ start: "14:00" }, null, new Date(2026, 10, 27, 13, 42)), 18)
    }

    // Pass-1 L6: now follows the daemon's zone, not the system's.
    function test_daemon_now_uses_daemon_zone() {
        const epoch = Math.floor(Date.now() / 1000)
        const d = Util.daemonNow({ now_epoch: epoch, utc_offset_min: 345 }, 0)
        const wall = ((Math.floor(epoch / 60) + 345) % 1440 + 1440) % 1440
        verify(Math.abs(d.getHours() * 60 + d.getMinutes() - wall) <= 1, "daemon wall clock")
        const sys = Util.daemonNow(null, 0)
        verify(Math.abs(sys.getTime() - Date.now()) < 2000, "falls back to the system clock")
        const skewed = Util.daemonNow({ utc_offset_min: -new Date().getTimezoneOffset() }, 3600 * 1000)
        verify(Math.abs(skewed.getTime() - Date.now() - 3600 * 1000) < 2000, "applies the daemon's clock skew")
    }

    // Pass-1 H4: a next event on another day shows its day, never "now".
    function test_next_tomorrow_is_not_now() {
        const d = clone(dayFixture)
        d.now = "21:34"
        d.next = { event_id: "e9", title: "Climbing session", start: "18:30", end: "20:00", in_min: 1256,
                   joinable: false, day_label: "Tomorrow", end_day_label: null }
        const late = new Date(2026, 10, 27, 21, 34)
        const desk = make(deskC, { tokens: tokensFor("walnut"), day: d, ahead: clone(aheadFixture), now: late })
        const shown = textsOf(desk)
        verify(shown.indexOf("Tomorrow 18:30") >= 0, shown.join("|"))
        verify(shown.indexOf("now") < 0, "not now")
        const tip = make(tipC, { tokens: tokensFor("walnut"), day: clone(d), now: late })
        verify(textsOf(tip).join("|").indexOf("Climbing session Tomorrow 18:30") >= 0)
        const h = make(hC, { tokens: tokensFor("walnut"), day: clone(d), now: late })
        compare(h.eventDue, false)
        compare(h.progress, -1)
    }

    // Pass-1 H5: a block ending at "24:00" draws to the end of the day.
    function test_block_to_midnight() {
        const d = clone(dayFixture)
        d.timeline = [{ id: "late", kind: "event", title: "Late film", start: "22:00", end: "24:00",
                        color: "#669ca9", past: false, joinable: false, end_day_label: null }]
        const p = make(popupC, { tokens: tokensFor("walnut"), day: d, now: lunchSoon })
        const blocks = findAll(p, "timelineBlock")
        compare(blocks.length, 1)
        const tl = blocks[0].parent
        const perHour = tl.height / (tl.endHour - tl.startHour)
        compare(tl.endHour, 24)
        verify(Math.abs(blocks[0].height - 2 * perHour) <= 3, "two hours tall: " + blocks[0].height + " vs " + 2 * perHour)
    }

    // Pass-1 H1: carried-over routine items stay off today's rail.
    function test_carried_routine_off_the_rail() {
        const d = clone(dayFixture)
        const before = make(vC, { tokens: tokensFor("walnut"), day: clone(d), now: lunchSoon }).segments.length
        d.routine.items.unshift({ id: "rx", title: "Water the plants", time: "18:00", state: "missed", day_label: "Wed" })
        const after = make(vC, { tokens: tokensFor("walnut"), day: d, now: lunchSoon }).segments.length
        compare(after, before)
    }

    function test_short_back_to_back_blocks_do_not_overlap() {
        const d = clone(dayFixture)
        d.timeline = [
            { id: "a", kind: "task", title: "Order a birthday card", start: "10:30", end: "10:40", color: "#e3966a", past: false },
            { id: "b", kind: "suggested", title: "Call a friend", start: "10:40", end: "10:55", color: "#f0a45e", past: false },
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

    // ── Pass 3 ───────────────────────────────────────────────

    // Every view draws every stress day, at 1x and 1.5x fonts, without a warning
    // and without a visible control outside the popup.
    function test_stress_days_data() {
        const rows = []
        const d = dayFixture, a = aheadFixture
        const days = { plain: d, long: Sc.dayLong(d), empty: Sc.dayEmpty(d), crowded: Sc.dayCrowded(d), offline: Sc.daySync(d, "offline", 1500), silent: Sc.daySync(d, "silent", 3) }
        for (const k in days)
            for (const s of [1, 1.5])
                rows.push({ tag: k + "/" + s, day: days[k], ahead: k === "long" ? Sc.aheadLong(a) : (k === "empty" ? Sc.aheadEmpty(a) : a), scale: s })
        return rows
    }
    function test_stress_days(data) {
        const t = tokensFor("walnut")
        t.s = data.scale
        const p = createTemporaryObject(popupC, tc, { tokens: t, day: clone(data.day), now: lunchSoon })
        p.width = p.implicitWidth
        waitForRendering(p)
        for (const b of controls(p)) {
            const r = b.mapToItem(p, 0, 0, b.width, b.height)
            verify(r.x >= 0 && r.x + r.width <= p.width + 0.5, (b.Accessible.name || b.text) + " is inside the popup: " + r)
        }
        const catchUp = findChild(p, "catchUp")
        for (const l of catchUp.parent.children)
            if (l !== catchUp && l.visible && l.text)
                verify(l.x + l.width <= catchUp.x || !catchUp.visible, "'" + l.text + "' stays clear of Catch up")
        make(deskC, { tokens: t, day: clone(data.day), ahead: clone(data.ahead), now: lunchSoon })
        make(hC, { tokens: t, day: clone(data.day), now: lunchSoon })
        make(vC, { tokens: t, day: clone(data.day), now: lunchSoon, width: 30 })
        make(tipC, { tokens: t, day: clone(data.day), now: lunchSoon })
    }

    // Visible, enabled buttons under an item.
    function controls(item, out) {
        out = out || []
        if (!item || !item.visible)
            return out
        if (item.focusPolicy !== undefined && item.clicked !== undefined)
            out.push(item)
        for (const k of item.children)
            controls(k, out)
        return out
    }

    // Before the first payload the popup and the card say so, and never call the day empty.
    function test_waiting_is_not_empty_data() {
        return [{ tag: "waiting", problem: "" }, { tag: "silent", problem: "silent" }, { tag: "unreadable", problem: "unreadable" }]
    }
    function test_waiting_is_not_empty(data) {
        for (const c of [popupC, deskC]) {
            const v = make(c, { tokens: tokensFor("walnut"), day: null, now: lunchSoon, problem: data.problem })
            const n = findChild(v, "notRunning")
            verify(n.visible)
            compare(n.mode, data.tag)
            verify(textsOf(v).indexOf("Nothing left today") < 0)
        }
    }

    function test_desktop_stale_and_empty() {
        const stale = make(deskC, { tokens: tokensFor("walnut"), day: Sc.daySync(dayFixture, "stale", 47), ahead: clone(aheadFixture), now: lunchSoon })
        verify(textsOf(stale).indexOf("Stale · updated 47 min ago") >= 0, textsOf(stale).join("|"))
        const signin = make(deskC, { tokens: tokensFor("walnut"), day: Sc.daySync(dayFixture, "needs_signin"), ahead: clone(aheadFixture), now: lunchSoon })
        verify(findChild(signin, "attentionBanner").visible)
        const empty = make(deskC, { tokens: tokensFor("walnut"), day: Sc.dayEmpty(dayFixture), ahead: Sc.aheadEmpty(aheadFixture), now: lunchSoon })
        compare(textsOf(empty).filter(t => t === "Nothing planned").length, 3)
    }

    // A slow "no" arrives after the row has left: the row returns and the user is told.
    function test_late_refusal_brings_the_row_back() {
        let answer = null
        const acts = fakeActions(true)
        acts.complete = (id, done) => { answer = done }
        const p = make(popupC, { tokens: tokensFor("walnut"), day: clone(dayFixture), now: lunchSoon, actions: acts })
        mouseClick(findChild(findChild(p, "taskRow-t1"), "check"))
        tryVerify(() => findChild(p, "taskRow-t1") === null, 2000, "the row leaves")
        p.day = clone(dayFixture) // a poll in between doesn't bring it back early
        wait(50)
        verify(findChild(p, "taskRow-t1") === null)
        answer(false, true)
        tryVerify(() => findChild(p, "taskRow-t1") !== null, 1000, "the row is back")
        const notice = findChild(p, "notice")
        verify(notice.visible && notice.text.indexOf("Reply to landlord") >= 0, notice.text)
        mouseClick(findChild(notice, "dismissNotice"))
        verify(!notice.visible)
    }

    function test_other_failures_are_told() {
        const d = clone(dayFixture)
        d.next.joinable = true
        const acts = fakeActions(true)
        acts.join = (id, done) => done(false, true)
        acts.catchUp = done => done(0, true)
        acts.requestSync = done => done(false, false)
        const p = make(popupC, { tokens: tokensFor("walnut"), day: d, now: new Date(2026, 10, 27, 13, 52), actions: acts })
        const notice = findChild(p, "notice")
        mouseClick(findAll(p, "join").filter(j => j.visible)[0])
        verify(notice.text.indexOf("meeting link") >= 0, notice.text)
        waitForRendering(p)
        mouseClick(findChild(p, "catchUp"))
        verify(notice.text.indexOf("routine") >= 0, notice.text)
        findAll(p, "")
        controls(p).filter(b => b.Accessible.name === "Sync now")[0].clicked()
        verify(notice.text.indexOf("sync") >= 0, notice.text)
    }

    // A poll with the same tasks keeps the rows, the focus and the open chips.
    function test_poll_keeps_focus_and_snooze() {
        const p = make(popupC, { tokens: tokensFor("walnut"), day: clone(dayFixture), now: lunchSoon, actions: fakeActions(true) })
        const row = findChild(p, "taskRow-t2")
        const snooze = findChild(row, "snooze")
        snooze.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Space)
        verify(row.snoozing)
        const d = clone(dayFixture)
        d.generation = 43
        d.now = "13:43"
        p.day = d
        wait(20)
        verify(findChild(p, "taskRow-t2") === row, "same row object")
        verify(snooze.activeFocus && row.snoozing)
        keyClick(Qt.Key_Escape)
        verify(!row.snoozing && snooze.activeFocus, "Escape closes the chips and keeps the focus")
    }

    function test_keyboard_reaches_and_works() {
        const acts = fakeActions(true)
        const d = clone(dayFixture)
        d.next.joinable = true
        const p = make(popupC, { tokens: tokensFor("walnut"), day: d, now: new Date(2026, 10, 27, 13, 52), actions: acts })
        const want = controls(p)
        const seen = []
        for (let i = 0; i < want.length + 3; ++i) {
            keyClick(Qt.Key_Tab)
            const f = p.Window.activeFocusItem
            if (want.indexOf(f) >= 0 && seen.indexOf(f) < 0) {
                seen.push(f)
                verify(f.visualFocus, "focus is visible on " + f.Accessible.name)
                verify(f.Accessible.name.length > 0, "the control has a name")
            }
        }
        compare(seen.length, want.length, "Tab reaches every control")
        findChild(findChild(p, "taskRow-t1"), "check").forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Return)
        compare(acts.calls[0][0], "Complete")
        tryVerify(() => findChild(p, "taskRow-t1") === null, 2000)
        tryVerify(() => findChild(findChild(p, "taskRow-t2"), "check").activeFocus, 1000, "the next task takes the focus")
    }

    // A popup shorter than its day scrolls, and follows the keyboard.
    function test_short_popup_scrolls_to_focus() {
        const p = make(popupC, { tokens: tokensFor("walnut"), day: clone(dayFixture), now: lunchSoon, height: 420 })
        const s = findChild(p, "scroller")
        verify(s.interactive)
        findChild(p, "catchUp").forceActiveFocus(Qt.TabFocusReason)
        const b = findChild(p, "catchUp")
        tryVerify(() => { const r = b.mapToItem(p, 0, 0, b.width, b.height); return r.y >= 0 && r.y + r.height <= 420 }, 1000)
    }

    // WCAG AA for each token pair the views use, over a black and a white backdrop.
    function test_contrast_data() {
        const rows = []
        for (const f of ["walnut", "paper"])
            for (const back of ["#000000", "#ffffff"])
                rows.push({ tag: f + " over " + back, face: Theme[f], back: back })
        return rows
    }
    function test_contrast(data) {
        const t = data.face
        const a = hex => hex.length === 9 ? parseInt(hex.substr(1, 2), 16) / 255 : 1
        const on = (top, under) => Util.mix(top, under, a(top))
        const surface = on(t.surface, data.back)
        const check = (name, fg, bg, need) => verify(Util.contrast(fg, bg) >= need, name + ": " + Util.contrast(fg, bg).toFixed(2) + " < " + need)
        const pairs = { surface: ["fg", "fg2", "fg3", "accentText", "warn"], chip: ["fg", "fg2", "fg3", "accentText"], warnSoft: ["fg", "fg3", "accentText", "warn"],
                        accentSoft: ["fg", "fg3", "accentText"], track: ["fg3"] }
        for (const bg in pairs)
            for (const fg of pairs[bg])
                check(fg + " on " + bg, t[fg], bg === "surface" ? surface : on(t[bg], surface), 4.5)
        check("accentInk on accent", t.accentInk, t.accent, 4.5)
        check("check ring", t.fg3, surface, 3)
        check("load bar", t.accent, on(t.track, surface), 3)
        // Blocks in any calendar colour, past ones and stale ones.
        for (const c of [t.calWork, t.calHome, t.calTask, "#0b3d91", "#7a1f3d", "#ffe082", "#808080", "#ff0000", "#000000", "#ffffff"]) {
            check("ink on " + c, Util.inkOn(c), c, 4.5)
            check("ink on stale " + c, Util.inkOn(Util.faded(c)), Util.faded(c), 4.5)
        }
        for (const c of [t.calWork, t.calHome, t.calTask, "#0b3d91", "#ffe082", "#ffffff"]) {
            const block = make(timelineBlockC, { tokens: F.tokens(t),
                                                 entry: { kind: "event", color: c, title: "Event", start: "09:00", end: "10:00" }, past: true })
            check("past " + c, String(block.textColor), block.fill, 4.5)
        }
        // Any Plasma accent the user follows.
        for (const c of ["#3daee9", "#81a1c1", "#ffff00", "#1d1d6b"])
            check("accent " + c, Util.readable(c, Util.mix(c, t.surface, 0.16), t.fg, 4.5), Util.mix(c, t.surface, 0.16), 4.5)
    }

    function test_reduced_motion() {
        const t = tokensFor("walnut")
        t.quick = t.standard = t.slow = t.exit = t.exitDelay = t.breathe = 0
        const p = make(popupC, { tokens: t, day: clone(dayFixture), now: lunchSoon, actions: fakeActions(true) })
        mouseClick(findChild(findChild(p, "taskRow-t1"), "check"))
        tryVerify(() => findChild(p, "taskRow-t1") === null, 100, "the row goes at once")
    }

    function test_normalize() {
        compare(Util.normalizeDay({ v: 1 }), null)
        compare(Util.normalizeDay({ v: 1, date: "2026-11-27", timeline: "x", ranked: [] }), null)
        compare(Util.normalizeAhead({ v: 1 }), null)
        const d = Util.normalizeDay(clone(dayFixture))
        compare(JSON.stringify(d.timeline.map(t => [t.id, t.start, t.end, t.color])), JSON.stringify(dayFixture.timeline.map(t => [t.id, t.start, t.end, t.color])))
        compare(d.ranked.length, dayFixture.ranked.length)
        compare(Util.normalizeAhead(clone(aheadFixture)).days.length, aheadFixture.days.length)
    }

    // ── Brand files ──────────────────────────────────────────

    // The drawings load in both faces, and only in the states they belong to.
    function test_illustrations_data() {
        return [{ tag: "walnut" }, { tag: "paper" }]
    }
    function test_illustrations(data) {
        const t = tokensFor(data.tag)
        const empty = make(popupC, { tokens: t, day: Sc.dayEmpty(dayFixture), now: lunchSoon })
        verify(findChild(findChild(empty, "emptyDay"), "illustration").visible)
        const full = make(popupC, { tokens: t, day: clone(dayFixture), now: lunchSoon })
        verify(!findChild(findChild(full, "emptyDay"), "illustration").visible)
        const names = { "": "", silent: "offline", unreadable: "offline" }
        for (const problem in names) {
            const p = make(popupC, { tokens: t, day: null, problem: problem, now: lunchSoon })
            const i = findChild(findChild(p, "notRunning"), "illustration")
            compare(i.name, names[problem])
            compare(i.visible, names[problem] !== "")
        }
        const off = make(popupC, { tokens: t, running: false })
        verify(findChild(findChild(off, "notRunning"), "illustration").visible)
    }

    Component { id: iconC; Icon {} }
    function test_glyph_cuts() {
        for (const g of [Glyphs.settings, Glyphs.offline, Glyphs.secretsLocked, Glyphs.snooze]) {
            for (const size of [16, 22]) {
                const i = createTemporaryObject(iconC, tc, { path: g, size: size })
                compare(i.grid, size)
                verify(g[size].length > 0)
            }
        }
        compare(createTemporaryObject(iconC, tc, { path: "M0 0L1 1" }).grid, 24)
    }

    // ── v0.2 fields ──────────────────────────────────────────

    // The total covers folded tasks; an older daemon leaves only the ranked ones to count.
    function test_overdue_total() {
        const d = clone(dayFixture)
        d.overdue = 7
        const p = make(popupC, { tokens: tokensFor("walnut"), day: d, now: lunchSoon })
        verify(textsOf(p).indexOf("7 overdue") >= 0, textsOf(p).join("|"))
        compare(make(tipC, { tokens: tokensFor("walnut"), day: d, now: lunchSoon }).overdue, 7)
        const folded = clone(dayFixture)
        folded.ranked.forEach(t => { t.overdue = false })
        folded.overdue = 1
        verify(make(vC, { tokens: tokensFor("walnut"), day: folded, now: lunchSoon }).anyOverdue)
        const old = Sc.dayOldDaemon(dayFixture)
        compare(make(tipC, { tokens: tokensFor("walnut"), day: old, now: lunchSoon }).overdue, 2)
        compare(Util.overdueCount(Util.normalizeDay(clone(old))), 2)
        compare(Util.overdueCount(Util.normalizeDay(Object.assign(clone(old), { overdue: "lots" }))), 2)
        compare(Util.overdueCount(Util.normalizeDay(Object.assign(clone(old), { overdue: 0 }))), 0)
    }

    function test_repeating_tasks_have_no_snooze() {
        const p = make(popupC, { tokens: tokensFor("walnut"), day: Util.normalizeDay(clone(dayFixture)), now: lunchSoon })
        verify(!findChild(findChild(p, "taskRow-t5"), "snooze").visible)
        verify(findChild(findChild(p, "taskRow-t1"), "snooze").visible)
        const old = make(popupC, { tokens: tokensFor("walnut"), day: Util.normalizeDay(Sc.dayOldDaemon(dayFixture)), now: lunchSoon, actions: fakeActions(false) })
        const row = findChild(old, "taskRow-t5")
        verify(findChild(row, "snooze").visible, "an older daemon doesn't say, so the button stays")
        mouseClick(findChild(row, "snooze"))
        waitForRendering(old)
        mouseClick(findChild(row, "snooze-tomorrow"))
        verify(findChild(old, "notice").text.indexOf("Repeating") >= 0, "and the refusal is explained")
    }

    function test_weekly_review_card() {
        for (const s of [1, 1.5]) {
            const t = tokensFor("walnut")
            t.s = s
            const v = make(deskC, { tokens: t, day: clone(dayFixture), ahead: Util.normalizeAhead(Sc.aheadReview(aheadFixture, 7)), now: lunchSoon })
            v.width = v.implicitWidth
            const c = findChild(v, "weeklyReview")
            verify(c.visible)
            const shown = textsOf(c)
            for (const text of ["24", "5", "7", "31", "done", "missed", "to triage", "unscheduled", "Mon 23 – Sun 29",
                                "Next week is heaviest on Tuesday (2 events · 6 h 24)."])
                verify(shown.some(x => String(x) === text), text)
        }
        const other = make(deskC, { tokens: tokensFor("walnut"), day: clone(dayFixture), ahead: clone(aheadFixture), now: lunchSoon })
        verify(!findChild(other, "weeklyReview").visible)
        verify(textsOf(other).indexOf("AHEAD") >= 0)
    }

    function test_review_says_when_days_are_missing() {
        const of = days => make(deskC, { tokens: tokensFor("walnut"), day: clone(dayFixture), ahead: Util.normalizeAhead(Sc.aheadReview(aheadFixture, days)), now: lunchSoon })
        verify(textsOf(of(4)).indexOf("Done and missed: 4 of 7 days logged") >= 0)
        verify(textsOf(of(7)).join("|").indexOf("days logged") < 0)
    }

    function test_review_is_optional() {
        compare(Util.normalizeAhead(clone(aheadFixture)).review, null)
        const old = clone(aheadFixture)
        delete old.review
        for (const r of [undefined, null, "x", [], {}, { done: "3", missed: 1 }])
            compare(Util.normalizeAhead(Object.assign(clone(old), { review: r })).review, null)
        const v = make(deskC, { tokens: tokensFor("walnut"), day: Sc.dayOldDaemon(dayFixture), ahead: old, now: lunchSoon })
        verify(!findChild(v, "weeklyReview").visible)
    }

    // Both places with the button: the popup's banner and the review card.
    function moveHost(where, day, acts) {
        const props = { tokens: tokensFor("walnut"), day: day, now: lunchSoon, actions: acts }
        if (where === "popup")
            return make(popupC, props)
        return make(deskC, Object.assign(props, { ahead: Util.normalizeAhead(Sc.aheadReview(aheadFixture, 7)) }))
    }

    function test_move_overdue_asks_first_data() {
        return [{ tag: "popup" }, { tag: "desktop" }]
    }
    function test_move_overdue_asks_first(data) {
        const acts = fakeActions(true)
        const v = moveHost(data.tag, Sc.dayOverdue(dayFixture), acts)
        const b = findChild(v, "movePress")
        verify(b.visible)
        compare(b.text, "Move 5 to today")
        mouseDoubleClickSequence(b)
        compare(acts.calls.length, 0, "a double click only asks")
        compare(b.text, "Yes, move 5 tasks")
        verify(textsOf(v).some(t => String(t).indexOf("There is no undo") >= 0))
        waitForRendering(v)
        mouseClick(findChild(v, "moveCancel"))
        compare(b.text, "Move 5 to today")
        compare(acts.calls.length, 0)
        mouseClick(b)
        wait(650)
        waitForRendering(v)
        mouseClick(b)
        compare(acts.calls.length, 1)
        compare(acts.calls[0][0], "MoveOverdue")
        compare(findChild(v, "notice").text, "Moved 5 tasks to today.")
    }

    function test_move_overdue_by_keyboard() {
        const acts = fakeActions(true)
        const v = moveHost("popup", Sc.dayOverdue(dayFixture), acts)
        const b = findChild(v, "movePress")
        b.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Return)
        compare(b.text, "Yes, move 5 tasks")
        keyClick(Qt.Key_Escape)
        compare(b.text, "Move 5 to today")
        keyClick(Qt.Key_Return)
        wait(650)
        keyClick(Qt.Key_Return)
        compare(acts.calls.length, 1)
    }

    function test_move_overdue_is_offered_only_when_possible() {
        const none = Sc.dayOverdue(dayFixture)
        none.overdue_movable = 0
        for (const day of [none, Object.assign(Sc.dayOldDaemon(dayFixture), { ranked: Sc.dayCrowded(Sc.dayOldDaemon(dayFixture)).ranked })]) {
            const v = moveHost("popup", day, fakeActions(true))
            verify(findChild(v, "overdueBanner").visible || day === none)
            verify(!findChild(v, "moveOverdue").visible)
        }
        const all = Sc.dayOverdue(dayFixture)
        all.overdue = 5
        compare(findChild(moveHost("popup", all, fakeActions(true)), "movePress").text, "Move all 5 to today")
    }

    function test_move_overdue_small_counts() {
        for (const count of [1, 2]) {
            const day = Sc.dayOverdue(dayFixture)
            day.overdue = count
            day.overdue_movable = count
            const v = moveHost("popup", day, fakeActions(true))
            verify(findChild(v, "overdueBanner").visible)
            const button = findChild(v, "movePress")
            verify(button.visible)
            mouseClick(button)
            verify(button.text.indexOf("Yes, move") === 0)
        }
    }

    Component {
        id: moverC
        OverdueMover {
            property var said: []
            overdue: 7
            movable: 5
            onFinished: (text, complete) => said = said.concat([[text, complete]])
        }
    }
    function started(acts) {
        const m = createTemporaryObject(moverC, tc, { actions: acts })
        m.press()
        m.armedAt -= 1000
        m.press()
        return m
    }

    function test_mover_reports_honestly_data() {
        return [
            { tag: "all", args: [5, true, false], says: "Moved 5 tasks to today.", complete: true },
            { tag: "some", args: [3, true, false], says: "Moved 3 of 5 tasks to today. The rest could not be confirmed; check your list.", complete: false },
            { tag: "none", args: [0, true, false], says: "No moves could be confirmed. Check your list before trying again.", complete: false },
            { tag: "gone", args: [false, false, false], says: "Thyme stopped answering, so only some tasks may have moved. Check your list before trying again.", complete: false }
        ]
    }
    function test_mover_reports_honestly(data) {
        const m = started({ moveOverdue: done => done(...data.args) })
        compare(m.phase, "idle")
        compare(JSON.stringify(m.said), JSON.stringify([[data.says, data.complete]]))
    }

    function test_mover_follows_the_day_after_a_timeout() {
        let calls = 0
        const m = started({ moveOverdue: done => { calls++; done(false, false, true) } })
        compare(m.phase, "waiting")
        m.press()
        compare(calls, 1, "it can't be started twice")
        m.movable = 3
        compare(m.label, "Moved 2 of 5…")
        compare(m.said.length, 0)
        m.movable = 0
        compare(JSON.stringify(m.said), JSON.stringify([["No movable overdue tasks remain.", false]]))
        compare(m.phase, "idle")
    }

    function test_mover_timeout_after_count_reaches_zero() {
        let answer
        const m = started({ moveOverdue: done => { answer = done } })
        m.movable = 0
        answer(false, false, true)
        compare(m.phase, "idle")
        compare(JSON.stringify(m.said), JSON.stringify([["No movable overdue tasks remain.", false]]))
    }

    // The question names a number; if that changes, it is asked again.
    function test_mover_asks_again_when_the_count_changes() {
        const m = createTemporaryObject(moverC, tc)
        m.press()
        m.movable = 6
        compare(m.phase, "idle")
    }
}
