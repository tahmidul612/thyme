// MoveOverdue that takes longer than the 25 s after which Plasma's D-Bus module
// gives up. Lives apart from the other live tests and runs beside them, against
// `mock_thymed.py --overdue --move-seconds 31`.
import QtQuick
import QtTest

import "../../build/io.github.tahmidul612.thyme.clock/contents/ui"
import "../plasmoid/FixtureTokens.js" as F

TestCase {
    id: tc
    name: "SlowMove"
    when: windowShown
    visible: true
    width: 900
    height: 1000

    function i18n(s, ...a) { return F.fill(s, a) }
    function i18np(s, p, n, ...a) { return F.fill(n === 1 ? s : p, [n].concat(a)) }

    AgendaClient { id: client }
    OverdueMover {
        id: mover
        property var results: []
        actions: client
        overdue: client.day ? client.day.overdue : 0
        movable: client.day ? client.day.overdue_movable : 0
        onFinished: (text, complete) => results = results.concat([[text, complete]])
    }
    SignalSpy { id: phases; target: mover; signalName: "phaseChanged" }

    function test_outlasts_the_call_timeout() {
        tryVerify(() => client.day !== null, 10000)
        compare(mover.movable, 5)
        mover.press()
        wait(mover.minConfirmMs + 50)
        mover.press()
        compare(mover.phase, "moving")
        tryCompare(mover, "phase", "waiting", 30000)
        compare(mover.results.length, 0, "the local timeout is not reported as a failure")
        compare(client.day.sync.state, "ok", "the day is still live")
        tryCompare(mover, "phase", "idle", 20000)
        compare(mover.results.length, 1)
        compare(mover.results[0][0], "No movable overdue tasks remain.")
        compare(mover.results[0][1], false)
    }
}
