// Routine state marker. State is never shown by colour alone: done is filled,
// missed is a thick ring, next is a filled accent dot, upcoming a thin ring.
import QtQuick

Rectangle {
    property string state_: "upcoming"
    width: 14
    height: 14
    radius: 7
    color: state_ === "done" ? Theme.ok : (state_ === "next" ? Theme.accent : Theme.base)
    border.width: state_ === "missed" ? 2.5 : (state_ === "upcoming" ? 2 : 0)
    border.color: state_ === "missed" ? Theme.warn : Theme.fg4
}
