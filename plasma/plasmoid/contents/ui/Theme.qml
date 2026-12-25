pragma Singleton
import QtQuick

// Static Hearth tokens (docs/design/tokens.md). Only constant tables live here,
// because every applet instance shares the QML engine; main.qml picks a face per
// instance and passes the resulting `tokens` object down.
QtObject {
    readonly property var walnut: ({
        name: "walnut",
        surface: "#f22a1b13",       // 95 % opaque
        ink: "#150a06",
        fg: "#f2eadb",
        fg2: "#d1c6b3",
        fg3: "#b3a593",
        line: "#49392f",
        track: "#392a21",
        chip: "#3c2c23",
        accent: "#ea8b60",
        accentText: "#f09a74",      // accent as text: AA on every Hearth surface
        accentInk: "#21110a",
        accentSoft: "#29ea8b60",    // accent at 16 %
        warn: "#f49194",
        warnSoft: "#21f49194",      // warn at 13 %
        ok: "#87b188",
        calWork: "#669ca9",
        calHome: "#87b188",
        calTask: "#e3966a",
        pin: "#d67161",
        blockInk: "#1d120c",        // text on coloured timeline blocks
        blockInk2: "#33221a",
        shadow: "#73140a05"
    })

    readonly property var paper: ({
        name: "paper",
        surface: "#f7f6eedc",       // 97 % opaque
        ink: "#3c291e",
        fg: "#2d1a10",
        fg2: "#513e31",
        fg3: "#6a5647",
        line: "#ddcfbc",
        track: "#e9dcc8",
        chip: "#e9dcc8",
        accent: "#b35025",
        accentText: "#8f3d18",
        accentInk: "#faf5ea",
        accentSoft: "#1fb35025",    // accent at 12 %
        warn: "#ac3037",
        warnSoft: "#1aac3037",      // warn at 10 %
        ok: "#4a754c",
        calWork: "#5a909d",
        calHome: "#73a074",
        calTask: "#c36c36",
        pin: "#b9473d",
        blockInk: "#1d120c",
        blockInk2: "#33221a",
        shadow: "#4d140a05"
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
