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
