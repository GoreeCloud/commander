pragma Singleton
import QtQuick
import QtCore

// What the owner chose, kept between starts: the guide, the tips and the keys.
QtObject {
    id: choices
    property Settings guide: Settings { category: "Guide"; property bool done: false; property int step: 0; property bool tips: true; property string seen: "" }
    property Settings keyboard: Settings { category: "Keyboard"; property string changed: "{}" }
    // True while a new key combination is awaited, so that the old ones do not act.
    property bool listening: false
    readonly property var actions: [
        { name: "access", part: "Go to", title: "Access", keys: "Ctrl+1" }, { name: "run", part: "Go to", title: "Running", keys: "Ctrl+2" },
        { name: "receipts", part: "Go to", title: "Receipts", keys: "Ctrl+3" }, { name: "settings", part: "Go to", title: "Settings", keys: "Ctrl+4" },
        { name: "stop", part: "Do", title: "Stop everything", keys: "Ctrl+Shift+S" }, { name: "search", part: "Do", title: "Search", keys: "Ctrl+K" },
        { name: "keys", part: "Do", title: "Show these shortcuts", keys: "Ctrl+Shift+/" }, { name: "close", part: "Do", title: "Close Commander", keys: "Ctrl+Q" }]
    readonly property var own: {
        try {
            const all = JSON.parse(keyboard.changed), good = {}
            for (const a of actions) if (typeof all[a.name] === "string" && all[a.name].length < 40) good[a.name] = all[a.name]
            return good
        } catch (e) { return {} }
    }
    function keysOf(name) { return name in own ? own[name] : actions.find(a => a.name === name).keys }
    // Answers with what is in the way, or with nothing when it is saved.
    function setKeys(name, keys) {
        if (keys && ["Ctrl+C", "Ctrl+V", "Ctrl+X", "Ctrl+A", "Ctrl+Z", "Ctrl+Shift+Z"].includes(keys)) return keys + " is for editing text."
        const other = keys ? actions.find(a => a.name !== name && keysOf(a.name) === keys) : undefined
        if (other) return keys + " is already “" + other.title + "”."
        const all = Object.assign({}, own)
        if (keys === actions.find(a => a.name === name).keys) delete all[name]; else all[name] = keys
        keyboard.changed = JSON.stringify(all)
        return ""
    }
    function resetKeys() { keyboard.changed = "{}" }
    function tipSeen(name) { return guide.seen.split(",").includes(name) }
    function tipDone(name) { if (!tipSeen(name)) guide.seen = guide.seen ? guide.seen + "," + name : name }
    function tipsAgain() { guide.seen = ""; guide.tips = true }
}
