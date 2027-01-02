pragma Singleton
import QtQuick
import QtCore

// Counts how the owner uses the app, only on this computer and only while it is switched on. Numbers, never names.
QtObject {
    id: tally
    property Settings kept: Settings { category: "Analytics"; property string counting: "on"; property string since: ""; property int opened: 0; property int given: 0; property int ended: 0; property int stopped: 0; property int stoppedAll: 0 }
    // Anything unclear in the settings means off.
    readonly property bool on: kept.counting === "on"
    readonly property var rows: [["Commander was opened", kept.opened], ["Permissions given", kept.given], ["Permissions ended", kept.ended], ["Commands stopped", kept.stopped], ["Everything stopped", kept.stoppedAll]]
    readonly property bool any: rows.some(r => r[1] > 0)
    function add(what) {
        // The guide says what is counted. Nothing is counted before that.
        if (!on || !Choices.guide.done) return
        if (!kept.since) kept.since = Qt.formatDate(new Date(), "yyyy-MM-dd")
        kept[what] = Math.max(0, kept[what]) + 1
    }
    function turn(yes) { kept.counting = yes ? "on" : "off" }
    function clear() { kept.opened = kept.given = kept.ended = kept.stopped = kept.stoppedAll = 0; kept.since = "" }
}
