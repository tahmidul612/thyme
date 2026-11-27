// Hearth lock-screen tokens (docs/design/tokens.md § Lock screen). Static only:
// the greeter shares one QML engine across every screen.
pragma Singleton
import QtQuick

QtObject {
    // Design canvas: views are laid out at 1440 × 810 and scaled to the screen.
    readonly property int canvasWidth: 1440
    readonly property int canvasHeight: 810

    readonly property color bgTop: "#21110a"
    readonly property color bgBottom: "#0e0503"
    readonly property color base: "#160a05"
    readonly property color glowAmber: Qt.rgba(0x6f / 255, 0x36 / 255, 0, 0.38)
    readonly property color glowSage: Qt.rgba(0x1f / 255, 0x41 / 255, 0x27 / 255, 0.26)

    // Text never goes above L 0.88, to limit burn-in.
    readonly property color fg: "#ded7c8"
    readonly property color fg2: "#c0b6a5"
    readonly property color fg3: "#a39684"
    readonly property color fg4: "#867867"
    readonly property color accent: "#ec915c"
    readonly property color accentSoft: Qt.rgba(0xec / 255, 0x91 / 255, 0x5c / 255, 0.14)
    readonly property color warn: "#ed8b8b"
    readonly property color warnSoft: Qt.rgba(0xed / 255, 0x8b / 255, 0x8b / 255, 0.12)
    readonly property color ok: "#87b188"
    readonly property color line: Qt.rgba(0xde / 255, 0xd7 / 255, 0xc8 / 255, 0.10)
    readonly property color track: Qt.rgba(0xde / 255, 0xd7 / 255, 0xc8 / 255, 0.07)
    readonly property color ink: "#100704"
    readonly property color blockInk: "#190f0a"
    readonly property color calHome: "#83aa84"
    readonly property color calWork: "#6096a3"
    readonly property color calTask: "#e3966a"

    readonly property color nightClock: "#af583d"
    readonly property color nightDim: "#89543c"
    readonly property color nightHi: "#b36b51"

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

    // With `titles: false` the daemon already replaces titles by kinds; the
    // view does it again so a leaked title can never reach the lock screen.
    function title(snap, text, kind) {
        if (!snap || snap.titles === false)
            return kindLabel(kind)
        return String(text === undefined || text === null ? "" : text)
    }

    function str(v) {
        return v === undefined || v === null ? "" : String(v)
    }

    function safeColor(c, fallback) {
        return /^#[0-9a-fA-F]{6}$/.test(String(c)) ? String(c) : fallback
    }

    // "HH:MM" → minutes after midnight, or -1.
    function toMin(hhmm) {
        const m = /^(\d{1,2}):(\d{2})$/.exec(String(hhmm))
        return m ? Number(m[1]) * 60 + Number(m[2]) : -1
    }

    // Arrays reaching a delegate's modelData arrive as QVariantList, not a JS
    // Array, so accept anything list-like (but never a string).
    function list(v, max) {
        if (!v || typeof v === "string" || typeof v.length !== "number")
            return []
        return Array.prototype.slice.call(v, 0, max)
    }
}
