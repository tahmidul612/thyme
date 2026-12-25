pragma Singleton
import QtQuick

// Static Hearth tokens (docs/design/tokens.md). Only constant tables live here,
// because every applet instance shares the QML engine; main.qml picks a face per
// instance and passes the resulting `tokens` object down.
QtObject {
    readonly property var walnut: ({
        name: "walnut",
        surface: "#f22a152b",       // 95 % opaque
        ink: "#160717",
        fg: "#f2eadb",
        fg2: "#d7c3b8",
        fg3: "#c0a2a6",
        line: "#50354e",
        track: "#3b253b",
        chip: "#422841",
        accent: "#f0a45e",
        accentText: "#f3ad6d",      // accent as text: AA on every Hearth surface
        accentInk: "#210d22",
        accentSoft: "#29f0a45e",    // accent at 16 %
        warn: "#f48a95",
        warnSoft: "#21f48a95",      // warn at 13 %
        ok: "#87b188",
        calWork: "#669ca9",
        calHome: "#c289b5",
        calTask: "#ea9764",
        pin: "#da6377",
        blockInk: "#180919",        // text on coloured timeline blocks
        blockInk2: "#2e192f",
        shadow: "#73140818"
    })

    readonly property var paper: ({
        name: "paper",
        surface: "#f7f6eedc",       // 97 % opaque
        ink: "#40203f",
        fg: "#2d142f",
        fg2: "#543652",
        fg3: "#6c4c64",
        line: "#e0cdbe",
        track: "#ebdbc9",
        chip: "#ebdbc9",
        accent: "#783166",
        accentText: "#6d2a5d",
        accentInk: "#faf5ea",
        accentSoft: "#1f783166",    // accent at 12 %
        warn: "#af2938",
        warnSoft: "#1aaf2938",      // warn at 10 %
        ok: "#4a754c",
        calWork: "#5a909d",
        calHome: "#bb79a5",
        calTask: "#d58042",
        pin: "#bb3f58",
        blockInk: "#180919",
        blockInk2: "#2e192f",
        shadow: "#4d140818"
    })

    // Base durations in ms (tokens.md § Motion), before the speed factor.
    readonly property var motion: ({
        quick: 150,
        standard: 280,
        slow: 450,
        exit: 450,
        exitDelay: 500,
        breathe: 4000,
        pillEvery: 8000
    })

    readonly property real cardRadius: 14
    readonly property real chipRadius: 13
    readonly property real outline: 1.5
}
