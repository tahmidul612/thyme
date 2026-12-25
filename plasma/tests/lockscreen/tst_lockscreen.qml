// Lock-screen tests. Run through plasma/tests/run.sh, which stages the
// packages, builds the broken-Agenda variant and sets up a private bus.
import QtQuick
import QtTest
import "../../build/io.github.tahmidul612.thyme.lock/contents/ui"
import "../../build/io.github.tahmidul612.thyme.lock/contents/ui/lock"
import "../../dev/Scenarios.js" as Sc

Item {
    id: stage
    width: 1440
    height: 810

    readonly property string pkg: Qt.resolvedUrl("../../build/io.github.tahmidul612.thyme.lock/contents/ui/")
    readonly property string brokenPkg: Qt.resolvedUrl("../../build/lock-broken/contents/ui/")
    readonly property var titles: ["Call a friend", "Desk reset", "Guitar practice", "Water the plants", "Laundry",
        "Lunch", "Breakfast", "Morning stretch", "Fridge clean-out", "Sort old mail", "Put the bins out",
        "Recycling day", "Pack for the trip", "Long weekend away", "Read", "Dinner", "Journal"]

    function fixture(name) {
        const xhr = new XMLHttpRequest()
        xhr.open("GET", Qt.resolvedUrl("../../dev/fixtures/" + name + ".json"), false)
        xhr.send()
        return JSON.parse(xhr.responseText)
    }

    // Every visible text string under an item.
    function texts(item, out) {
        out = out || []
        if (!item || item.visible === false || item.opacity === 0)
            return out
        if (item.text !== undefined && typeof item.text === "string" && item.text.length)
            out.push(item.text)
        for (let i = 0; i < item.children.length; ++i)
            texts(item.children[i], out)
        return out
    }

    function findRoot(item, name) {
        if (!item) return null
        if (item.objectName === name) return item
        for (let i = 0; i < item.children.length; ++i) {
            const r = findRoot(item.children[i], name)
            if (r) return r
        }
        return null
    }

    Component {
        id: lockViewComp
        LockView { width: 1440; height: 810; reduceMotion: true; clock: "13:42"; nowMin: 822 }
    }

    Component {
        id: agendaComp
        Agenda { width: 1440; height: 810 }
    }

    TestCase {
        name: "LockRoot"
        when: windowShown

        function rootFrom(base) {
            const c = Qt.createComponent(base + "main.qml")
            compare(c.status, Component.Ready, c.errorString())
            const root = c.createObject(stage, { width: 1440, height: 810 })
            verify(root !== null)
            return root
        }

        function loaderOf(root) {
            for (let i = 0; i < root.children.length; ++i)
                if (root.children[i].status !== undefined && root.children[i].source !== undefined)
                    return root.children[i]
            return null
        }

        function test_broken_agenda_falls_back() {
            ignoreWarning(/not installed|Agenda\.qml/)
            const root = rootFrom(stage.brokenPkg)
            const loader = loaderOf(root)
            verify(loader !== null)
            tryCompare(loader, "status", Loader.Error, 5000)
            compare(root.agendaLive, false)
            const shown = stage.texts(root)
            verify(shown.length === 1 && /^\d\d:\d\d$/.test(shown[0]), "fallback clock only: " + shown)
            root.destroy()
        }

        function test_no_daemon_keeps_fallback() {
            const root = rootFrom(stage.pkg)
            const loader = loaderOf(root)
            tryCompare(loader, "status", Loader.Ready, 5000)
            wait(300)
            compare(loader.item.ready, false)
            compare(root.agendaLive, false)
            verify(/^\d\d:\d\d$/.test(stage.texts(root)[0]))
            root.destroy()
        }
    }

    TestCase {
        name: "LockStates"
        when: windowShown

        function init() { failOnWarning(/.*/) }

        function render(fixtureName, view) {
            const v = createTemporaryObject(lockViewComp, stage, { view: view })
            v.snapshot = stage.fixture(fixtureName)
            wait(50)
            return v
        }

        function test_states_data() {
            const rows = []
            for (const f of ["lock-day", "lock-night", "lock-off", "lock-morning", "lock-notitles"])
                for (const v of ["today", "ahead"])
                    rows.push({ tag: f + "/" + v, fixture: f, view: v })
            return rows
        }

        function test_states(data) {
            const v = render(data.fixture, data.view)
            const shown = stage.texts(v)
            const state = v.snap.state
            if (state === "day") {
                verify(shown.indexOf(data.view === "today" ? "TODAY" : "AHEAD") >= 0, shown.join("|"))
            } else if (state === "morning" && data.view === "today") {
                verify(shown.indexOf("TODAY’S TOP 3") >= 0, shown.join("|"))
            } else if ((state === "night" || state === "off") && data.view === "today") {
                verify(shown.indexOf("13:42") >= 0, shown.join("|"))
                verify(shown.indexOf("TODAY") < 0)
            } else if ((state === "night" || state === "off") && data.view === "ahead") {
                compare(shown.length, 0, "the Ahead screen is blank at night: " + shown)
            }
        }

        function test_titles_false_hides_titles_data() {
            const rows = []
            for (const f of ["lock-day", "lock-night", "lock-off", "lock-morning"])
                for (const v of ["today", "ahead"])
                    rows.push({ tag: f + "/" + v, fixture: f, view: v })
            return rows
        }

        function test_titles_false_hides_titles(data) {
            const snap = stage.fixture(data.fixture)
            snap.titles = false // titles still present: the view must hide them itself
            const v = createTemporaryObject(lockViewComp, stage, { view: data.view })
            v.snapshot = snap
            wait(50)
            const shown = stage.texts(v).join("\n")
            for (const t of stage.titles)
                verify(shown.indexOf(t) < 0, data.tag + " leaked title '" + t + "'")
            if (snap.state === "day")
                verify(shown.indexOf("Task") >= 0 || shown.indexOf("Event") >= 0, data.tag)
        }

        function test_morning_top3_detail_and_strings() {
            const snap = stage.fixture("lock-morning")
            const v = createTemporaryObject(lockViewComp, stage, { view: "today" })
            v.snapshot = snap
            wait(50)
            verify(stage.texts(v).indexOf("Moved from Wednesday · 11:00") >= 0, "detail is the sub-line")
            const legacy = stage.fixture("lock-morning")
            legacy.morning.top3 = ["Fridge clean-out", "Water the plants"]
            const w = createTemporaryObject(lockViewComp, stage, { view: "today" })
            w.snapshot = legacy
            wait(50)
            verify(stage.texts(w).indexOf("Water the plants") >= 0, "bare strings still render")
        }

        function findLane(item) {
            if (!item) return null
            if (item.carried !== undefined && item.yAt !== undefined) return item
            for (let i = 0; i < item.children.length; ++i) {
                const r = findLane(item.children[i])
                if (r) return r
            }
            return null
        }

        // Pass-1 H1: a missed item from an earlier day is not drawn on today's hour rule.
        function test_carried_routine_above_the_lane() {
            const snap = stage.fixture("lock-day")
            snap.routine.items.unshift({ title: "Water the plants", time: "18:00", state: "missed", day_label: "Wed" })
            const v = createTemporaryObject(lockViewComp, stage, { view: "today", nowMin: 645 })
            v.snapshot = snap
            wait(50)
            const shown = stage.texts(v)
            verify(shown.indexOf("Wed 18:00 · missed") >= 0, shown.join("|"))
            const lane = findLane(v)
            compare(lane.carried.length, 1)
            verify(lane.routineItems.every(r => r.title !== "Water the plants"), "not on the hour rule")
            verify(lane.carriedHeight > 0 && lane.yAt(lane.startMin) >= lane.carriedHeight, "the rule starts below it")
        }

        // Pass-1 H4: tomorrow's first event is never "now", and in_min spans midnight.
        function test_next_on_another_day() {
            const snap = stage.fixture("lock-day")
            snap.now = "21:34"
            snap.next = { title: "Climbing session", start: "18:30", end: "20:00", in_min: 1256, day_label: "Tomorrow", end_day_label: null }
            const v = createTemporaryObject(lockViewComp, stage, { view: "today", nowMin: 21 * 60 + 34, clock: "21:34" })
            v.snapshot = snap
            wait(50)
            const shown = stage.texts(v)
            verify(shown.indexOf("now") < 0, shown.join("|"))
            verify(shown.indexOf("in 20 h 56") >= 0, shown.join("|"))
            verify(shown.indexOf("Tomorrow 18:30 – 20:00") >= 0, shown.join("|"))
            verify(shown.join("|").indexOf("Then ") < 0, "no same-day Then line")
            compare(Theme.minutesUntilNext({ now: "23:50", next: { in_min: 20 } }, 5), 5)
        }

        // Pass-1 H5: "24:00" ends draw to the end of the day.
        function test_block_to_midnight() {
            compare(Theme.toMin("24:00"), 1440)
            compare(Theme.toMin("24:30"), -1)
            const snap = stage.fixture("lock-day")
            snap.timeline = [{ kind: "event", title: "Late film", start: "22:00", end: "24:00", color: "#87b188", end_day_label: null }]
            snap.next = { title: "Late film", start: "22:00", end: "24:00", in_min: 30, day_label: null, end_day_label: "Tomorrow" }
            const v = createTemporaryObject(lockViewComp, stage, { view: "today", nowMin: 21 * 60 + 30 })
            v.snapshot = snap
            wait(50)
            const lane = findLane(v)
            compare(lane.blocks.length, 1)
            compare(lane.blocks[0].end, 1440)
            verify(stage.texts(v).indexOf("22:00 – Tomorrow") >= 0, stage.texts(v).join("|"))
        }

        function test_hostile_snapshot_renders() {
            const v = createTemporaryObject(lockViewComp, stage, { view: "today" })
            v.snapshot = { v: 1, state: "day", titles: true, timeline: [{ kind: "event", title: "<b>x</b>", start: "bad", color: "javascript:1" }],
                           routine: { items: "nope" }, ranked: [{ title: "<a href='x'>y</a>", rank: "z" }], ahead: null }
            wait(50)
            verify(stage.texts(v).indexOf("<a href='x'>y</a>") >= 0, "markup shown literally")
        }

        function test_empty_snapshot_renders() {
            const v = createTemporaryObject(lockViewComp, stage, { view: "today" })
            v.snapshot = { v: 1, state: "day" }
            wait(50)
            // Pass 3: no day in the snapshot is not a free day.
            const shown = stage.texts(v)
            verify(shown.indexOf("Free for the rest of the day") < 0, shown.join("|"))
            verify(shown.indexOf("Nothing ranked for today") < 0, shown.join("|"))
            verify(shown.indexOf("13:42") >= 0)
        }
    }

    TestCase {
        name: "LockStress"
        when: windowShown

        function init() { failOnWarning(/.*/) }

        function show(snap, view, props) {
            const v = createTemporaryObject(lockViewComp, stage, Object.assign({ view: view }, props || {}))
            v.snapshot = snap
            wait(50)
            return v
        }

        // Visible text items with their place in the view.
        function boxes(item, root, out) {
            if (!item || !item.visible || item.opacity === 0)
                return out
            if (typeof item.text === "string" && item.text.length)
                out.push({ text: item.text, r: item.mapToItem(root, 0, 0, item.width, item.height) })
            for (let i = 0; i < item.children.length; ++i)
                boxes(item.children[i], root, out)
            return out
        }

        function test_scenarios_data() {
            const rows = []
            for (const f of ["lock-day", "lock-morning", "lock-night", "lock-off"])
                for (const sc of ["lockLong", "lockEmpty", "lockCrowded", "lockStale", "lockNoTitles"])
                    for (const v of ["today", "ahead"])
                        rows.push({ tag: f + "/" + sc + "/" + v, fixture: f, scenario: sc, view: v })
            return rows
        }
        function test_scenarios(data) {
            const v = show(Sc[data.scenario](stage.fixture(data.fixture)), data.view)
            for (const b of boxes(v, v, []))
                verify(b.r.x >= 0 && b.r.x + b.r.width <= 1440 && b.r.y + b.r.height <= 810, "'" + b.text + "' is on the screen: " + b.r)
        }

        function findLane(item) {
            if (item.carried !== undefined && item.yAt !== undefined)
                return item
            for (let i = 0; i < item.children.length; ++i) {
                const r = findLane(item.children[i])
                if (r)
                    return r
            }
            return null
        }

        function test_crowded_lane_has_no_overlap() {
            const lane = findLane(show(Sc.lockCrowded(stage.fixture("lock-day")), "today"))
            const bs = lane.blocks
            verify(bs.length > 8)
            for (let i = 0; i < bs.length; ++i)
                for (let j = i + 1; j < bs.length; ++j)
                    verify(bs[i].end <= bs[j].start || bs[j].end <= bs[i].start || (bs[i].col !== bs[j].col && bs[i].cols === bs[j].cols),
                           "blocks " + i + " and " + j)
            const rows = lane.routineRows
            for (let i = 1; i < rows.length; ++i)
                verify(lane.yAt(rows[i].min) - lane.yAt(rows[i - 1].min) >= 16, "routine rows " + i)
            compare(rows.reduce((n, r) => n + r.parts.length + r.more, 0), lane.routineItems.length, "every step is shown or counted")
        }

        function test_stale_shows_in_every_view() {
            for (const c of [["lock-day", "today"], ["lock-day", "ahead"], ["lock-morning", "today"]])
                verify(stage.texts(show(stage.fixture(c[0]), c[1], { stale: true })).indexOf("Not synced recently") >= 0, c.join("/"))
        }

        function test_empty_ahead_says_so() {
            compare(stage.texts(show(Sc.lockEmpty(stage.fixture("lock-day")), "ahead")).filter(t => t === "Nothing planned").length, 3)
        }

        // Only an explicit `titles: true` shows titles.
        function test_titles_need_an_explicit_yes_data() {
            return [{ tag: "missing", v: undefined }, { tag: "null", v: null }, { tag: "string", v: "false" }, { tag: "number", v: 1 }]
        }
        function test_titles_need_an_explicit_yes(data) {
            for (const f of ["lock-day", "lock-morning", "lock-night"]) {
                for (const view of ["today", "ahead"]) {
                    const snap = stage.fixture(f)
                    snap.titles = data.v
                    const shown = stage.texts(show(snap, view)).join("\n")
                    for (const t of stage.titles)
                        verify(shown.indexOf(t) < 0, f + "/" + view + " leaked '" + t + "'")
                }
            }
        }

        function test_unknown_state_is_quiet() {
            const snap = stage.fixture("lock-day")
            snap.state = "party"
            const shown = stage.texts(show(snap, "today"))
            verify(shown.indexOf("13:42") >= 0 && shown.indexOf("TODAY") < 0, shown.join("|"))
        }

        // AA for text on the gradient and its brightest glow; 3:1 for the large night text.
        function test_contrast() {
            const hex = c => String(c)
            const mix = (a, b, k) => "#" + [1, 3, 5].map(i => Math.round(parseInt(a.substr(i, 2), 16) * k + parseInt(b.substr(i, 2), 16) * (1 - k)).toString(16).padStart(2, "0")).join("")
            const ratio = (a, b) => { const x = Theme.luminance(a), y = Theme.luminance(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05) }
            const glow = mix("#6f3600", hex(Theme.bgTop), 0.38)
            for (const bg of [hex(Theme.bgTop), glow, hex(Theme.bgBottom)]) {
                for (const fg of ["fg", "fg2", "fg3", "accent", "warn"])
                    verify(ratio(hex(Theme[fg]), bg) >= 4.5, fg + " on " + bg + ": " + ratio(hex(Theme[fg]), bg))
                verify(ratio(hex(Theme.accent), mix(hex(Theme.accent), bg, 0.14)) >= 4.5, "accent on the next card")
                for (const q of [[0.55, 0.7], [0.40, 0.8]]) {
                    const dim = mix("#000000", bg, q[0])
                    for (const fg of ["nightClock", "nightDim", "nightHi"])
                        verify(ratio(mix(hex(Theme[fg]), dim, q[1]), dim) >= 3, fg + " at " + q + ": " + ratio(mix(hex(Theme[fg]), dim, q[1]), dim))
                }
            }
            for (const bg of [hex(Theme.bgTop), hex(Theme.bgBottom)]) // no glow there
                verify(ratio(mix(hex(Theme.fg3), bg, Theme.asideOpacity), bg) >= 4.5, "the quieter Ahead on " + bg)
            for (const c of ["#87b188", "#669ca9", "#e3966a", "#0b3d91", "#7a1f3d", "#ffe082", "#808080"])
                verify(ratio(Theme.inkOn(c), c) >= 4.5, "ink on " + c)
        }
    }

    TestCase {
        name: "LockAgenda"
        when: windowShown

        function test_accepts_only_valid_snapshots() {
            const a = createTemporaryObject(agendaComp, stage)
            verify(!a.accept("not json"))
            verify(!a.accept(JSON.stringify({ v: 2, state: "day" })))
            verify(!a.accept(JSON.stringify({ v: 1 })))
            verify(!a.accept("x".repeat(20000)))
            compare(a.ready, false)
            verify(a.accept(JSON.stringify(stage.fixture("lock-day"))))
            compare(a.ready, true)
            // A bad payload later keeps the last good snapshot.
            verify(!a.accept("{"))
            compare(a.snapshot.state, "day")
        }

        // Past midnight with no fresh snapshot, yesterday's day gives way to the clock.
        function test_yesterday_is_not_shown_as_today() {
            const a = createTemporaryObject(agendaComp, stage)
            verify(a.accept(JSON.stringify(stage.fixture("lock-day"))))
            a.snapshotDay -= 1
            a.tick()
            compare(a.ready, true, "a snapshot from minutes ago stays while the new one is fetched")
            a.lastOkMs -= 16 * 60 * 1000
            a.tick()
            compare(a.ready, false)
            verify(a.accept(JSON.stringify(stage.fixture("lock-day"))))
            compare(a.ready, true)
        }

        function test_retries_back_off() {
            const a = createTemporaryObject(agendaComp, stage)
            a.failures = 0
            const waits = []
            for (let i = 0; i < 8; ++i) {
                a.tryLater()
                waits.push(a.retryMs)
            }
            compare(waits.slice(0, 3).join(), "10000,20000,40000")
            compare(waits[7], 300000)
        }

        // Pass-1 L6: the clock follows the daemon's clock and zone.
        function test_clock_uses_daemon_zone() {
            const a = createTemporaryObject(agendaComp, stage)
            const snap = stage.fixture("lock-day")
            const epoch = Math.floor(Date.now() / 1000) - 3600 // the daemon's clock is an hour behind
            snap.now_epoch = epoch
            snap.utc_offset_min = 345
            verify(a.accept(JSON.stringify(snap)))
            const wall = ((Math.floor(epoch / 60) + 345) % 1440 + 1440) % 1440
            verify(Math.abs(a.nowMin - wall) <= 1, a.nowMin + " vs " + wall)
            compare(a.clock, String(Math.floor(a.nowMin / 60)).padStart(2, "0") + ":" + String(a.nowMin % 60).padStart(2, "0"))
            // Without the fields, the system clock.
            const b = createTemporaryObject(agendaComp, stage)
            verify(b.accept(JSON.stringify(stage.fixture("lock-day"))))
            const d = new Date()
            verify(Math.abs(b.nowMin - (d.getHours() * 60 + d.getMinutes())) <= 1)
        }

        function test_drift_never_repeats_last_three() {
            const a = createTemporaryObject(agendaComp, stage)
            const seen = []
            for (let i = 0; i < 200; ++i) {
                const o = a.nextOffset()
                const k = o.join(",")
                verify(seen.slice(-3).indexOf(k) < 0, "repeat at " + i + ": " + k)
                verify(Math.abs(o[0]) <= 40 && Math.abs(o[1]) <= 40)
                seen.push(k)
            }
        }

        function test_view_alternates_with_phase() {
            const a = createTemporaryObject(agendaComp, stage)
            a.accept(JSON.stringify(stage.fixture("lock-day")))
            a.epochS = 0
            const first = a.view
            a.epochS = a.swapEveryS + 1
            verify(a.view !== first, "the view swaps each period")
        }
    }

    Item {
        id: promptHost
        property bool uiVisible: false
        width: 1440; height: 810
    }

    TestCase {
        name: "LockMotion"
        when: windowShown

        function test_drift_styles_data() {
            return [{ tag: "glide", style: "glide" }, { tag: "fade", style: "fade" }]
        }

        function test_drift_styles(data) {
            const v = createTemporaryObject(lockViewComp, stage, { view: "today", reduceMotion: false, moveStyle: data.style })
            v.snapshot = stage.fixture("lock-day")
            v.drift(-36, 22)
            tryCompare(v, "dx", -36, 4000)
            tryCompare(v, "dy", 22, 4000)
            wait(Theme.fade)
            const mover = v.children[v.children.length - 1].children[0]
            compare(mover.opacity, 1, "content visible again after the move")
        }

        function test_prompt_fades_content() {
            const a = createTemporaryObject(agendaComp, promptHost)
            a.accept(JSON.stringify(stage.fixture("lock-day")))
            a.wallpaperRoot = promptHost
            tryVerify(() => a.promptHolder === promptHost, 3000, "prompt holder found by the walk")
            const content = a.children[a.children.length - 1].children[a.children[a.children.length - 1].children.length - 1]
            compare(content.opacity, 1)
            promptHost.uiVisible = true
            tryCompare(content, "opacity", 0, 2000)
            promptHost.uiVisible = false
            tryCompare(content, "opacity", 1, 2000)
        }
    }
}
