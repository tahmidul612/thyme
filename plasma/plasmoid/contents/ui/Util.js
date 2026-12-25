// Pure helpers shared by the plasmoid views. No QML context, no I/O.
.pragma library

function pad(n) {
    return (n < 10 ? "0" : "") + n
}

// "HH:MM" → minutes since midnight; NaN for anything else. "24:00" (an end
// at the day's midnight or later, per the contract) is 1440.
function minutes(hhmm) {
    if (typeof hhmm !== "string")
        return NaN
    const m = /^(\d{1,2}):(\d{2})$/.exec(hhmm)
    if (!m)
        return NaN
    const v = Number(m[1]) * 60 + Number(m[2])
    return v <= 1440 ? v : NaN
}

// "Now" on the daemon's clock and in its zone (contract: now_epoch,
// utc_offset_min), as a Date whose local fields read the daemon's wall time.
// `skewMs` is now_epoch − the system clock when the payload arrived. Without
// those fields this is the system clock.
function daemonNow(payload, skewMs) {
    const t = Date.now() + (skewMs || 0)
    if (!payload || typeof payload.utc_offset_min !== "number")
        return new Date(t)
    const systemOffset = -new Date(t).getTimezoneOffset()
    return new Date(t + (payload.utc_offset_min - systemOffset) * 60000)
}

// Signed minutes from wall time `at` to `now`, taking the short way round
// midnight (23:50 → 00:05 is +15, 13:42 → 12:00 is −102).
function sinceMinutes(at, now) {
    let d = now - at
    if (d > 720)
        d -= 1440
    else if (d < -720)
        d += 1440
    return d
}

// Minutes until `next` starts: the daemon's `in_min` (right across midnight)
// less the minutes since the payload's `now`; falls back to the start time.
function nextIn(next, payload, date) {
    if (!next)
        return NaN
    if (typeof next.in_min === "number") {
        const at = minutes(payload ? payload.now : null)
        if (isNaN(at))
            return next.in_min
        return next.in_min - Math.floor(sinceMinutes(at, nowMinutes(date)))
    }
    return minutesUntil(next.start, date)
}

// "Tomorrow 09:00" for a next event on another day, else "09:00".
function nextWhen(next) {
    if (!next)
        return ""
    return (next.day_label ? next.day_label + " " : "") + (next.start || "")
}

function nowMinutes(date) {
    return date.getHours() * 60 + date.getMinutes() + date.getSeconds() / 60
}

function hhmm(date) {
    return pad(date.getHours()) + ":" + pad(date.getMinutes())
}

// "YYYY-MM-DD" → local Date at noon (noon dodges DST edges).
function parseDate(iso) {
    const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(iso || "")
    return m ? new Date(Number(m[1]), Number(m[2]) - 1, Number(m[3]), 12) : null
}

function isoDate(d) {
    return d.getFullYear() + "-" + pad(d.getMonth() + 1) + "-" + pad(d.getDate())
}

// ISO 8601 week number.
function isoWeek(date) {
    const d = new Date(Date.UTC(date.getFullYear(), date.getMonth(), date.getDate()))
    const day = d.getUTCDay() || 7
    d.setUTCDate(d.getUTCDate() + 4 - day)
    const yearStart = new Date(Date.UTC(d.getUTCFullYear(), 0, 1))
    return Math.ceil(((d - yearStart) / 86400000 + 1) / 7)
}

// Minutes until "HH:MM" from the local clock (negative once it has started).
function minutesUntil(hhmmStr, date) {
    const t = minutes(hhmmStr)
    return isNaN(t) ? NaN : Math.ceil(t - nowMinutes(date))
}

// 42 cells (6 weeks, Monday first) for the month containing `year`/`month0`.
// Each cell: { day, iso, inMonth }.
function monthGrid(year, month0) {
    const first = new Date(year, month0, 1, 12)
    const lead = (first.getDay() + 6) % 7
    const cells = []
    for (let i = 0; i < 42; ++i) {
        const d = new Date(year, month0, 1 - lead + i, 12)
        cells.push({ day: d.getDate(), iso: isoDate(d), inMonth: d.getMonth() === month0 })
    }
    return cells
}

// Assign side-by-side lanes to overlapping blocks. Input items need numeric
// `s` and `e` (minutes); `endOf(item)` gives the extent used for overlap
// (the drawn end, which a minimum block height can push past `e`).
// Returns copies with `lane` and `lanes`.
function layoutLanes(items, endOf) {
    const end = endOf || (it => it.e)
    const sorted = items.slice().sort((a, b) => a.s - b.s || end(b) - end(a))
    const out = []
    let cluster = []
    let clusterEnd = -1
    const flush = () => {
        const laneEnds = []
        for (const it of cluster) {
            let lane = laneEnds.findIndex(laneEnd => laneEnd <= it.s)
            if (lane < 0) {
                lane = laneEnds.length
                laneEnds.push(end(it))
            } else {
                laneEnds[lane] = end(it)
            }
            it.lane = lane
        }
        for (const it of cluster)
            it.lanes = laneEnds.length
        out.push(...cluster)
        cluster = []
    }
    for (const src of sorted) {
        const it = Object.assign({}, src)
        if (cluster.length && it.s >= clusterEnd) {
            flush()
            clusterEnd = -1
        }
        cluster.push(it)
        clusterEnd = Math.max(clusterEnd, end(it))
    }
    if (cluster.length)
        flush()
    return out
}

// All overdue tasks, ranked or folded. A daemon before v0.2 doesn't send the
// total; then only the ranked ones can be counted.
function overdueCount(day) {
    if (!day)
        return 0
    if (typeof day.overdue === "number")
        return day.overdue
    return (day.ranked || []).filter(t => t.overdue).length
}

// Parse a JSON payload from the daemon; null when it isn't a v1 object.
function parsePayload(text) {
    try {
        const v = JSON.parse(String(text))
        return v && typeof v === "object" && v.v === 1 ? v : null
    } catch (e) {
        return null
    }
}

// A colour string with a new alpha (0–1). Accepts #rrggbb or #aarrggbb.
function alpha(hex, a) {
    const s = String(hex)
    const rgb = s.length === 9 ? s.slice(3) : s.slice(1)
    const aa = Math.round(Math.max(0, Math.min(1, a)) * 255).toString(16)
    return "#" + (aa.length < 2 ? "0" + aa : aa) + rgb
}

// Relative luminance of #rrggbb / #aarrggbb (alpha ignored).
function luminance(hex) {
    const s = String(hex)
    const rgb = s.length === 9 ? s.slice(3) : s.slice(1)
    const ch = [0, 2, 4].map(i => {
        const c = parseInt(rgb.substr(i, 2), 16) / 255
        return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4)
    })
    return 0.2126 * ch[0] + 0.7152 * ch[1] + 0.0722 * ch[2]
}

// ── Colour ───────────────────────────────────────────────────

function channels(hex) {
    const s = String(hex)
    const rgb = s.length === 9 ? s.slice(3) : s.slice(1)
    return [0, 2, 4].map(i => parseInt(rgb.substr(i, 2), 16))
}

// `top` at opacity `a` over `under`, as an opaque #rrggbb.
function mix(top, under, a) {
    const t = channels(top), u = channels(under)
    return "#" + t.map((c, i) => {
        const h = Math.round(c * a + u[i] * (1 - a)).toString(16)
        return h.length < 2 ? "0" + h : h
    }).join("")
}

// `hex` with 60 % of its colour taken out: stale data loses colour, not contrast.
function faded(hex) {
    const c = channels(hex)
    const g = Math.round(0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2])
    const grey = "#" + [g, g, g].map(v => (v < 16 ? "0" : "") + v.toString(16)).join("")
    return mix(grey, hex, 0.6)
}

// WCAG contrast ratio of two opaque colours.
function contrast(a, b) {
    const x = luminance(a), y = luminance(b)
    return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05)
}

// Text colour for a filled block: Hearth's inks when they reach AA, else the
// better of black and white (one of which always does).
function inkOn(fill) {
    for (const ink of ["#1d120c", "#faf5ea"])
        if (contrast(ink, fill) >= 4.5)
            return ink
    return contrast("#000000", fill) >= contrast("#ffffff", fill) ? "#000000" : "#ffffff"
}

// `color`, moved towards `fg` until it reaches `ratio` on `bg`.
function readable(color, bg, fg, ratio) {
    for (let a = 0; a < 1; a += 0.1) {
        const c = mix(fg, color, a)
        if (contrast(c, bg) >= ratio)
            return c
    }
    return mix(fg, fg, 1)
}

// ── Payload shape ────────────────────────────────────────────
// The views trust their input, so every field is checked here once. A payload
// that isn't the promised view at all is null (the caller keeps the last good
// one); a bad entry inside a good payload is dropped or replaced by a default.

function _str(v, fallback) {
    if (typeof v === "string")
        return v.length > 500 ? v.slice(0, 500) : v
    return typeof v === "number" && isFinite(v) ? String(v) : fallback
}

function _num(v, fallback) {
    return typeof v === "number" && isFinite(v) ? v : fallback
}

function _obj(v) {
    return v !== null && typeof v === "object" && !Array.isArray(v) ? v : null
}

function _list(v, fix) {
    return Array.isArray(v) ? v.map(e => _obj(e)).filter(e => e !== null).map(fix).filter(e => e !== null) : []
}

function _color(v) {
    return typeof v === "string" && /^#[0-9a-fA-F]{6}$/.test(v) ? v : null
}

function _count(v) {
    return Math.max(0, Math.round(_num(v, 0)))
}

function _sync(v) {
    const s = _obj(v)
    if (!s || typeof s.state !== "string")
        return null
    return { state: s.state, updated_min_ago: _num(s.updated_min_ago, null), message: _str(s.message, null) }
}

function _block(t) {
    if (isNaN(minutes(t.start)))
        return null
    return Object.assign({}, t, {
        id: _str(t.id, ""), kind: _str(t.kind, "event"), title: _str(t.title, ""),
        end: _str(t.end, t.start), color: _color(t.color), end_day_label: _str(t.end_day_label, null)
    })
}

function normalizeDay(v) {
    if (!_obj(v) || !Array.isArray(v.timeline) || !Array.isArray(v.ranked) || !parseDate(_str(v.date, "")))
        return null
    const next = _obj(v.next), routine = _obj(v.routine), month = _obj(v.month)
    return Object.assign({}, v, {
        now: _str(v.now, ""),
        sync: _sync(v.sync),
        all_day: _list(v.all_day, a => ({ title: _str(a.title, ""), detail: _str(a.detail, ""), calendar_color: _color(a.calendar_color) })),
        next: next && !isNaN(minutes(next.start)) ? Object.assign({}, next, {
            event_id: _str(next.event_id, ""), title: _str(next.title, ""), end: _str(next.end, ""), in_min: _num(next.in_min, null),
            day_label: _str(next.day_label, null), end_day_label: _str(next.end_day_label, null)
        }) : null,
        free_until: _str(v.free_until, null),
        timeline: _list(v.timeline, _block),
        routine: routine ? {
            done: _count(routine.done), total: _count(routine.total), missed: _count(routine.missed),
            items: _list(routine.items, r => Object.assign({}, r, { title: _str(r.title, ""), time: _str(r.time, ""), state: _str(r.state, "upcoming") }))
        } : null,
        ranked: _list(v.ranked, t => _str(t.task_id, "") === "" ? null : Object.assign({}, t, {
            task_id: _str(t.task_id, ""), title: _str(t.title, ""), reason: _str(t.reason, ""), meta: _str(t.meta, ""), overdue: t.overdue === true,
            recurring: typeof t.recurring === "boolean" ? t.recurring : undefined
        })),
        folded: _count(v.folded),
        overdue: typeof v.overdue === "number" ? _count(v.overdue) : null,
        overdue_movable: _count(v.overdue_movable),
        drift_alerts: _list(v.drift_alerts, a => ({ title: _str(a.title, ""), late: _str(a.late, "") })),
        month: month ? { busy: Array.isArray(month.busy) ? month.busy.filter(d => typeof d === "string") : [] } : null
    })
}

function _review(v) {
    const r = _obj(v)
    if (!r || typeof r.done !== "number" || typeof r.missed !== "number")
        return null
    const days = Math.min(7, _count(r.logged_days))
    return {
        range_label: _str(r.range_label, ""), done: _count(r.done), missed: _count(r.missed), triage: _count(r.triage),
        overdue_movable: _count(r.overdue_movable), unscheduled: _count(r.unscheduled), note: _str(r.note, ""),
        logged_days: days, incomplete: r.incomplete === true
    }
}

function normalizeAhead(v) {
    if (!_obj(v) || !Array.isArray(v.days))
        return null
    const pick = _obj(v.someday_pick)
    return Object.assign({}, v, {
        days: _list(v.days, d => ({
            date: parseDate(_str(d.date, "")) ? d.date : "", label: _str(d.label, ""), short: _str(d.short, ""),
            load_pct: _num(d.load_pct, 0), load_label: _str(d.load_label, ""),
            items: _list(d.items, i => ({ time: _str(i.time, ""), title: _str(i.title, ""), kind: _str(i.kind, "task") })),
            routine_summary: _str(d.routine_summary, "")
        })),
        week: _list(v.week, w => ({
            date: _str(w.date, ""), dow: _str(w.dow, ""), day: _num(w.day, 0), load_pct: _num(w.load_pct, 0),
            done: _count(w.done), missed: _count(w.missed), is_today: w.is_today === true
        })),
        review: _review(v.review),
        someday_pick: pick && _str(pick.title, "") !== "" ? { title: _str(pick.title, "") } : null
    })
}
