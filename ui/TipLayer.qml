import QtQuick
import QtQuick.Templates as T

// Short tips that point at the real controls. They cover nothing that stops access, and can be ended at any time.
Item {
    id: layer
    required property var app
    property string shown: ""
    property int done: 0
    property int total: 0
    property rect at: Qt.rect(0, 0, 0, 0)
    readonly property var tips: [
        { name: "stop", place: "access", find: "stopAll", title: "This stops everything", text: "Nobody can use this computer until you turn it on again. What is running ends too." },
        { name: "list", place: "access", find: "row-", title: "Each line is one permission", text: "Choose one to see what it can do, who decides and when it ends. You can end it there." },
        { name: "one", place: "run", find: "stopOne", title: "Stop just this one", text: "It ends at once. Your permissions stay as they are." },
        { name: "receipts", place: "receipts", find: "receiptsComplete", title: "Your receipts are complete", text: "Commander checks that no line was changed or removed. If one was, it says so here." }]
    readonly property var tip: tips.find(t => t.name === shown) ?? null
    readonly property var open: !Choices.guide.done || !Choices.guide.tips ? [] : tips.filter(t => !Choices.tipSeen(t.name) && possible(t.name))
    visible: tip !== null && at.width > 0
    function possible(name) { return name === "one" ? owner.running.length > 0 : name === "receipts" ? owner.receiptState === "intact" : !owner.stopped && owner.permissions.length > 0 }
    function search(item, name) {
        if (!item || !item.visible || item === layer) return null
        if (item.objectName && (name.endsWith("-") ? item.objectName.startsWith(name) : item.objectName === name)) return item
        for (const c of item.children) { const f = search(c, name); if (f) return f }
        return null
    }
    // Finds the next tip for the page that is open, and where its control is right now.
    function look() {
        if (shown && (!possible(shown) || app.place !== tip.place || !Choices.guide.tips)) shown = ""
        if (!shown) {
            const next = open.find(t => t.place === app.place)
            if (!next) { at = Qt.rect(0, 0, 0, 0); if (!open.length) { done = 0; total = 0 } return }
            if (!total || done >= total) { done = 0; total = open.length }
            shown = next.name
        }
        const item = search(app.contentItem, tip.find)
        if (!item || item.width < 1) { at = Qt.rect(0, 0, 0, 0); return }
        const p = item.mapToItem(layer, 0, 0)
        const r = Qt.rect(Math.round(p.x), Math.round(p.y), Math.round(item.width), Math.round(item.height))
        if (r.x !== at.x || r.y !== at.y || r.width !== at.width || r.height !== at.height) at = r
    }
    function next() {
        const was = shown
        Choices.tipDone(was); shown = ""; done++
        const more = open.find(t => t.place === app.place) ?? open[0]
        if (more && more.place !== app.place) app.go(more.place)
        Qt.callLater(look)
    }
    function stop() { Choices.guide.tips = false; shown = ""; done = 0; total = 0; at = Qt.rect(0, 0, 0, 0) }
    Timer { interval: 250; repeat: true; running: layer.shown !== "" || layer.open.length > 0; triggeredOnStart: true; onTriggered: layer.look() }

    Rectangle {
        x: layer.at.x - 10; y: layer.at.y - 8; width: layer.at.width + 20; height: layer.at.height + 16; radius: 24
        color: "transparent"; border.width: 7; border.color: Look.tip
        Rectangle { anchors.fill: parent; anchors.margins: 3; radius: 21; color: "transparent"; border.width: 4; border.color: Look.amber }
    }
    Rectangle {
        id: bubble
        objectName: "tip"
        readonly property real room: layer.height - layer.at.y - layer.at.height
        readonly property bool under: room > height + 40
        // On something wide, the tip stays near its beginning.
        readonly property bool broad: layer.at.width > 400
        readonly property real middle: broad ? layer.at.x + 70 : layer.at.x + layer.at.width / 2
        width: Math.min(330, layer.width - 24); height: inside.implicitHeight + 32; radius: 22; color: Look.tip
        x: Math.max(12, Math.min(layer.width - width - 12, broad ? layer.at.x + 24 : middle - width / 2)); y: under ? layer.at.y + layer.at.height + 24 : Math.max(12, layer.at.y - height - 24)
        Accessible.role: Accessible.Dialog; Accessible.name: layer.tip ? "Tip: " + layer.tip.title + ". " + layer.tip.text : ""
        Rectangle { width: 20; height: 20; rotation: 45; radius: 3; color: Look.tip; x: Math.max(22, Math.min(parent.width - 42, bubble.middle - bubble.x - 10)); y: bubble.under ? -7 : parent.height - 13 }
        MouseArea { anchors.fill: parent }
        Column {
            id: inside
            x: 20; y: 18; width: parent.width - 40; spacing: 6
            Item {
                width: parent.width; height: title.implicitHeight
                Words { id: title; width: parent.width - count.implicitWidth - 12; text: layer.tip?.title ?? ""; color: Look.tipInk; font.pixelSize: 18; lineHeight: 25; font.weight: Font.DemiBold; Accessible.ignored: true }
                Words { id: count; visible: layer.total > 1; anchors.right: parent.right; y: 3; text: (layer.done + 1) + " of " + layer.total; color: Look.tipSoft; font.pixelSize: 14; lineHeight: 20; wrapMode: Text.NoWrap }
            }
            Words { width: parent.width; text: layer.tip?.text ?? ""; color: Look.tipSoft; lineHeight: 24; Accessible.ignored: true }
            Item {
                width: parent.width; height: 50
                T.Button {
                    id: enough
                    objectName: "tipStop"
                    y: 4; height: 44; width: enoughText.implicitWidth + 12; x: -6; text: "No more tips"; Accessible.name: text
                    onClicked: layer.stop()
                    contentItem: Item { Words { id: enoughText; anchors.centerIn: parent; text: enough.text; color: Look.tipInk; font.pixelSize: 15; font.weight: Font.Medium; font.underline: true; wrapMode: Text.NoWrap; Accessible.ignored: true } }
                    background: Rectangle { radius: 14; color: "transparent"; border.width: enough.visualFocus ? 2 : 0; border.color: Look.tipInk }
                }
                T.Button {
                    id: forth
                    objectName: "tipNext"
                    y: 4; height: 44; width: forthText.implicitWidth + 40; anchors.right: parent.right; text: layer.open.length > 1 ? "Next" : "Got it"; Accessible.name: text
                    onClicked: layer.next()
                    contentItem: Item { Words { id: forthText; anchors.centerIn: parent; text: forth.text; color: "#0B2A30"; font.pixelSize: 15; font.weight: Font.DemiBold; wrapMode: Text.NoWrap; Accessible.ignored: true } }
                    background: Rectangle { radius: 16; color: Look.amber; opacity: forth.down ? 0.8 : 1; Rectangle { anchors.fill: parent; anchors.margins: -4; radius: 20; color: "transparent"; border.width: 2; border.color: Look.tipInk; visible: forth.visualFocus } }
                }
            }
        }
    }
}
