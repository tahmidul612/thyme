// Hearth lock-screen tokens (docs/design/tokens.md § Lock screen). Static only:
// the greeter shares one QML engine across every screen.
pragma Singleton
import QtQuick

QtObject {
    // Design canvas: views are laid out at 1440 × 810 and scaled to the screen.
    readonly property int canvasWidth: 1440
    readonly property int canvasHeight: 810

    readonly property color bgTop: "#210d22"
    readonly property color bgBottom: "#0a030c"
    readonly property color base: "#130515"
    readonly property color glowAmber: Qt.rgba(0x6e / 255, 0x28 / 255, 0x2b / 255, 0.38)
    readonly property color glowPlum: Qt.rgba(0x56 / 255, 0x27 / 255, 0x59 / 255, 0.34)

    // Text never goes above L 0.88, to limit burn-in.
    readonly property color fg: "#ded7c8"
    readonly property color fg2: "#c7b3a8"
    readonly property color fg3: "#b09396"
    readonly property color fg4: "#8b727d" // marks only: too dim for text (3.5:1 on the glow)
    readonly property color accent: "#eba25f"
    readonly property color accentSoft: Qt.rgba(0xeb / 255, 0xa2 / 255, 0x5f / 255, 0.14)
    readonly property color warn: "#f18792"
    readonly property color warnSoft: Qt.rgba(0xf1 / 255, 0x87 / 255, 0x92 / 255, 0.12)
    readonly property color ok: "#87b188"
    readonly property color line: Qt.rgba(0xde / 255, 0xd7 / 255, 0xc8 / 255, 0.10)
    readonly property color track: Qt.rgba(0xde / 255, 0xd7 / 255, 0xc8 / 255, 0.07)
    readonly property color ink: "#0d040e"
    readonly property color blockInk: "#150815"
    readonly property color calHome: "#be86b2"
    readonly property color calWork: "#6096a3"
    readonly property color calTask: "#ea9764"

    // Dim, but every night glyph is large text and keeps 3:1 at night's opacity.
    readonly property color nightClock: "#d16b77"
    readonly property color nightDim: "#c36c6d"
    readonly property color nightHi: "#d78c71"

    // Ahead beside the morning briefing: as quiet as AA allows, with no glow behind it.
    readonly property real asideOpacity: 0.85

    // Motion (tokens.md § Motion), in ms.
    readonly property int promptFade: 300
    readonly property int glide: 1600
    readonly property int fade: 900
    readonly property int nightFade: 2000
    readonly property int ambientA: 75000
    readonly property int ambientB: 95000

    // Drift offsets: a ±40 px set; Agenda never repeats the last three.
    readonly property var driftOffsets: [[0, 0], [-36, 22], [32, -18], [-26, -26], [36, 24],
                                         [14, 28], [-32, 8], [24, -34]]

    readonly property FontLoader numerals: FontLoader {
        source: Qt.resolvedUrl("../../fonts/BricolageGrotesque.ttf")
    }
    readonly property string numFamily: numerals.status === FontLoader.Ready ? numerals.font.family : "sans-serif"

    // ── Helpers ────────────────────────────────────────────────
    function kindLabel(kind) {
        switch (kind) {
        case "event":
        case "allday":
            return qsTr("Event")
        case "busy":
            return qsTr("Busy")
        case "routine":
            return qsTr("Routine")
        default:
            return qsTr("Task")
        }
    }

    // Titles show only on an explicit `titles: true`: a missing or odd value hides them.
    function showTitles(snap) {
        return !!snap && snap.titles === true
    }

    // With `titles: false` the daemon already replaces titles by kinds; the
    // view does it again so a leaked title can never reach the lock screen.
    function title(snap, text, kind) {
        if (!showTitles(snap))
            return kindLabel(kind)
        return String(text === undefined || text === null ? "" : text)
    }

    function str(v) {
        return v === undefined || v === null ? "" : String(v)
    }

    function safeColor(c, fallback) {
        return /^#[0-9a-fA-F]{6}$/.test(String(c)) ? String(c) : fallback
    }

    function luminance(hex) {
        const ch = [1, 3, 5].map(i => {
            const c = parseInt(String(hex).substr(i, 2), 16) / 255
            return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4)
        })
        return 0.2126 * ch[0] + 0.7152 * ch[1] + 0.0722 * ch[2]
    }

    // Dark or light text for a block in a calendar's own #rrggbb colour.
    function inkOn(fill) {
        const l = luminance(fill)
        return (l + 0.05) / (luminance("#150815") + 0.05) >= 4.5 ? "#150815"
             : (luminance("#ded7c8") + 0.05) / (l + 0.05) >= 4.5 ? "#ded7c8"
             : (l > 0.179 ? "#000000" : "#ffffff")
    }

    // "HH:MM" → minutes after midnight, or -1. "24:00" (an end at the day's
    // midnight or later) is 1440.
    function toMin(hhmm) {
        const m = /^(\d{1,2}):(\d{2})$/.exec(String(hhmm))
        if (!m)
            return -1
        const v = Number(m[1]) * 60 + Number(m[2])
        return v <= 1440 ? v : -1
    }

    // Minutes until the next event, from the daemon's `in_min` (correct across
    // midnight) less the time since the snapshot's `now`.
    function minutesUntilNext(snap, nowMin) {
        const n = snap ? snap.next : null
        if (!n)
            return NaN
        const at = toMin(snap.now)
        if (typeof n.in_min === "number" && at >= 0) {
            // Signed, the short way round midnight (23:50 → 00:05 is +15).
            let since = nowMin - at
            if (since > 720)
                since -= 1440
            else if (since < -720)
                since += 1440
            return n.in_min - since
        }
        if (typeof n.in_min === "number")
            return n.in_min
        const s = toMin(n.start)
        return s < 0 ? NaN : s - nowMin
    }

    // "Tomorrow 09:00 – 10:00", "22:00 – 24:00", "22:00 – Tomorrow".
    function span(item) {
        if (!item)
            return ""
        const start = (item.day_label ? str(item.day_label) + " " : "") + str(item.start)
        if (!item.end)
            return start
        const end = item.end_day_label ? str(item.end_day_label) + (item.end !== "24:00" ? " " + str(item.end) : "") : str(item.end)
        return start + " – " + end
    }

    // Arrays reaching a delegate's modelData arrive as QVariantList, not a JS
    // Array, so accept anything list-like (but never a string). Holes and nulls
    // are dropped, so delegates never see one.
    function list(v, max) {
        if (!v || typeof v === "string" || typeof v.length !== "number")
            return []
        return Array.prototype.slice.call(v).filter(e => e !== null && e !== undefined).slice(0, max)
    }
}
