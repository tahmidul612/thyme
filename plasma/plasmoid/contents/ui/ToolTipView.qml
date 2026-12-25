pragma ComponentBehavior: Bound

import QtQuick

import "Phrases.js" as Phrases
import "Util.js" as Util

// Hover tooltip: date and week, the next event, task counts.
Column {
    id: tip

    property var tokens
    property var day
    property date now: new Date()
    property bool running: true

    readonly property var next: day ? day.next : null
    readonly property real inMin: Util.nextIn(next, day, now)
    readonly property var sync: day ? day.sync : null
    readonly property var ranked: day && day.ranked ? day.ranked : []
    readonly property int overdue: ranked.filter(t => t.overdue).length
    readonly property int total: ranked.length + (day && day.folded ? day.folded : 0)

    padding: 14
    topPadding: 12
    bottomPadding: 12
    spacing: 1

    PText {
        tokens: tip.tokens
        text: i18n("%1 · Week %2", Qt.formatDate(tip.now, "dddd d MMMM"), Util.isoWeek(tip.now))
        size: 13.5
        font.weight: Font.DemiBold
    }
    PText {
        visible: tip.running && text !== ""
        tokens: tip.tokens
        size: 13.5
        color: tip.tokens.fg2
        width: Math.min(implicitWidth, 380 * tip.tokens.s)
        wrapMode: Text.Wrap
        text: {
            let parts = []
            if (tip.next && tip.next.day_label)
                parts.push(i18n("%1 %2", tip.next.title, Util.nextWhen(tip.next)))
            else if (tip.next && !isNaN(tip.inMin))
                parts.push(tip.next.title + " " + Phrases.until(tip.inMin))
            if (tip.day && tip.day.free_until)
                parts.push(i18n("free until %1", tip.day.free_until))
            return parts.join(" · ")
        }
    }
    Row {
        visible: tip.running && !!tip.day
        spacing: 0
        PText {
            tokens: tip.tokens
            size: 13.5
            color: tip.tokens.fg2
            text: i18np("%1 task today", "%1 tasks today", tip.total)
        }
        PText {
            visible: tip.overdue > 0
            tokens: tip.tokens
            size: 13.5
            color: tip.tokens.warn
            text: " · " + i18np("%1 overdue", "%1 overdue", tip.overdue)
        }
    }
    PText {
        visible: tip.running && text !== ""
        tokens: tip.tokens
        size: 12
        color: tip.tokens.fg2
        text: tip.sync && tip.sync.state !== "ok" ? Phrases.syncLabel(tip.sync) : ""
    }
    PText {
        visible: !tip.running
        tokens: tip.tokens
        size: 13.5
        color: tip.tokens.fg2
        text: i18n("Thyme isn't running")
    }
    PText {
        topPadding: 4
        tokens: tip.tokens
        size: 12
        color: tip.tokens.fg3
        text: i18n("Click for the full agenda")
    }
}
