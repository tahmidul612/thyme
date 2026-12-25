// Invented stress days for the renderers and the tests: each function takes a
// parsed fixture and returns a changed copy.
.pragma library

var LONG = "Quarterly planning workshop with the facilities, catering and transport teams about the summer open day"
var UNBROKEN = "Donaudampfschifffahrtsgesellschaftskapitänsmützenabzeichenverordnung"

function clone(v) {
    return JSON.parse(JSON.stringify(v))
}

function pad(n) {
    return (n < 10 ? "0" : "") + n
}

// Overlapping meetings all day: three or four lanes at the worst.
function crowdedTimeline() {
    const out = []
    const colors = ["#669ca9", "#87b188", "#0b3d91", "#ffe082", "#7a1f3d"]
    for (let i = 0; i < 18; ++i) {
        const s = 8 * 60 + i * 40
        const e = Math.min(1440, s + 30 + (i % 4) * 35)
        out.push({ id: "c" + i, kind: i % 5 === 3 ? "task" : (i % 7 === 6 ? "suggested" : "event"),
                   title: i % 4 === 0 ? LONG : "Meeting " + (i + 1), start: pad(Math.floor(s / 60)) + ":" + pad(s % 60),
                   end: pad(Math.floor(e / 60)) + ":" + pad(e % 60), color: colors[i % 5], past: false,
                   joinable: i % 3 === 0, end_day_label: null })
    }
    return out
}

// ── DayView ──────────────────────────────────────────────────
function dayLong(day) {
    const d = clone(day)
    d.next.title = LONG
    d.all_day = [{ title: LONG, detail: "day 3 of 7", calendar_color: "#87b188" }]
    d.timeline.forEach((t, i) => { t.title = i % 2 ? LONG : UNBROKEN })
    d.ranked.forEach((t, i) => { t.title = i % 2 ? UNBROKEN + UNBROKEN : LONG; t.meta = "Overdue by 12 days · deadline today · P1 · fits before the next event" })
    d.drift_alerts = [{ title: LONG, late: "15 h 42" }, { title: UNBROKEN, late: "2 h" }]
    d.routine.items.forEach(r => { r.title = LONG })
    return d
}

function dayEmpty(day) {
    const d = clone(day)
    d.all_day = []
    d.timeline = []
    d.ranked = []
    d.next = null
    d.free_until = null
    d.folded = 0
    d.overdue = 0
    d.overdue_movable = 0
    d.drift_alerts = []
    d.routine = { done: 0, total: 0, missed: 0, items: [] }
    return d
}

function dayCrowded(day) {
    const d = clone(day)
    d.timeline = crowdedTimeline()
    d.ranked.forEach(t => { t.overdue = true; t.meta = "Overdue by 4 days · P1" })
    d.folded = 137
    d.overdue = 41
    d.overdue_movable = 38
    d.drift_alerts = [{ title: "Morning stretch", late: "5 h 42" }, { title: "Breakfast", late: "5 h" }]
    d.routine.missed = 4
    return d
}

function daySync(day, state, ago) {
    const d = clone(day)
    d.sync = { state: state, updated_min_ago: ago === undefined ? 42 : ago, message: null }
    return d
}

function dayOverdue(day) {
    const d = clone(day)
    d.overdue = 7
    d.overdue_movable = 5
    return d
}

// What a v0.1 daemon sends: no overdue total, no `recurring`.
function dayOldDaemon(day) {
    const d = clone(day)
    delete d.overdue
    delete d.overdue_movable
    d.ranked.forEach(t => { delete t.recurring })
    return d
}

// ── AheadView ────────────────────────────────────────────────
function aheadEmpty(ahead) {
    const a = clone(ahead)
    a.days.forEach(d => { d.items = []; d.load_pct = 0; d.load_label = "Free"; d.routine_summary = "" })
    a.week.forEach(w => { w.load_pct = 0; w.done = 0; w.missed = 0 })
    a.summary = ""
    a.someday_pick = null
    return a
}

// The review day; `days` is on how many of the seven Thyme synced.
function aheadReview(ahead, days) {
    const a = clone(ahead)
    a.review = {
        range_label: "Mon 23 – Sun 29", done: 24, missed: 5, logged_days: days, incomplete: days < 7,
        note: "Next week is heaviest on Tuesday (2 events · 6 h 24).", triage: 7, overdue_movable: 5, unscheduled: 31,
        next_week: { range_label: "Mon 30 – Sun 6", load_pct: 45, heaviest: { date: "2026-12-01", label: "Tuesday", load_pct: 80, load_label: "2 events · 6 h 24" } }
    }
    return a
}

function aheadLong(ahead) {
    const a = clone(ahead)
    a.days.forEach(d => {
        d.items = [0, 1, 2, 3, 4, 5, 6].map(i => ({ time: i ? pad(9 + i) + ":00" : "", title: i % 2 ? LONG : UNBROKEN + UNBROKEN,
                                                    kind: ["task", "event", "bin", "allday"][i % 4] }))
        d.load_pct = 100
        d.load_label = "12 tasks · 9 h 45"
    })
    a.week.forEach(w => { w.done = 12; w.missed = 11 })
    a.someday_pick = { task_id: "t9", title: LONG }
    return a
}

// ── LockSnapshot ─────────────────────────────────────────────
function lockLong(snap) {
    const s = clone(snap)
    const t = LONG.slice(0, 80)
    s.all_day = [t, t]
    s.next.title = t
    s.timeline.forEach((b, i) => { b.title = i % 2 ? t : UNBROKEN })
    s.routine.items.forEach(r => { r.title = t })
    s.ranked.forEach(r => { r.title = t; r.reason = t })
    s.drift_alert = t
    s.ahead.summary = t + " " + t
    s.ahead.range_label = "Wednesday 28 September – Friday 30 September"
    s.ahead.days.forEach(d => {
        d.label = "Donnerstag"
        d.load_label = "12 tasks · 9 h 45"
        d.items = [0, 1, 2, 3, 4, 5].map(i => ({ time: pad(9 + i) + ":00", title: i % 2 ? t : UNBROKEN, kind: "event" }))
    })
    s.night.next_routine = t
    s.morning.lines = [t, t, t, t]
    s.morning.top3 = [0, 1, 2].map(() => ({ title: t, detail: t }))
    return s
}

function lockEmpty(snap) {
    const s = clone(snap)
    s.all_day = []
    s.next = null
    s.timeline = []
    s.routine = { done: 0, total: 0, missed: 0, items: [] }
    s.ranked = []
    s.folded = 0
    s.drift_alert = null
    s.ahead.summary = ""
    s.ahead.days.forEach(d => { d.items = []; d.load_pct = 0; d.load_label = "Free"; d.routine_summary = "" })
    s.night = { next_routine: null, next_routine_time: null }
    s.morning = { greeting: "Good morning", lines: [], top3: [] }
    return s
}

function lockCrowded(snap) {
    const s = clone(snap)
    s.timeline = crowdedTimeline().slice(0, 12)
    s.routine.items = []
    for (let i = 0; i < 16; ++i)
        s.routine.items.push({ title: "Step " + (i + 1), time: pad(8 + Math.floor(i / 3)) + ":" + pad((i % 3) * 10),
                               state: ["done", "missed", "next", "upcoming"][i % 4], day_label: null })
    s.routine.items.unshift({ title: "Water the plants", time: "18:00", state: "missed", day_label: "Wed" })
    return s
}

function lockStale(snap) {
    const s = clone(snap)
    s.stale = true
    return s
}

function lockNoTitles(snap) {
    const s = clone(snap)
    s.titles = false
    return s
}
