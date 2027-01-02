import QtQuick
import QtQuick.Templates as T

Column {
    id: page
    property string waits: ""
    property string problem: ""
    readonly property bool tight: width < 480
    Component.onDestruction: Choices.listening = false
    function end() { waits = ""; Choices.listening = false }
    function named(event) {
        const k = event.key
        if (k >= Qt.Key_F1 && k <= Qt.Key_F12) return "F" + (k - Qt.Key_F1 + 1)
        if (k > 0x20 && k < 0x7f) return String.fromCharCode(k)
        return ({ [Qt.Key_Left]: "Left", [Qt.Key_Right]: "Right", [Qt.Key_Up]: "Up", [Qt.Key_Down]: "Down", [Qt.Key_Home]: "Home", [Qt.Key_End]: "End", [Qt.Key_PageUp]: "PgUp", [Qt.Key_PageDown]: "PgDown" })[k] ?? ""
    }
    Words { width: parent.width; topPadding: 8; color: Look.soft; text: "Every button also works with Tab and Space." }
    Repeater {
        model: Choices.actions
        Column {
            id: entry
            required property var modelData
            required property int index
            readonly property bool first: index === 0 || Choices.actions[index - 1].part !== modelData.part
            readonly property bool last: index === Choices.actions.length - 1 || Choices.actions[index + 1].part !== modelData.part
            readonly property string keys: Choices.keysOf(modelData.name)
            readonly property bool waiting: page.waits === modelData.name
            width: page.width
            Part { visible: entry.first; text: entry.modelData.part; topPadding: entry.index ? 16 : 12 }
            Item {
                width: parent.width; height: page.tight ? 78 : 47
                Words { y: page.tight ? 10 : 12; width: page.tight ? change.x - 8 : parent.width * 0.44; text: entry.modelData.title; font.weight: Font.Medium; wrapMode: Text.NoWrap; elide: Text.ElideRight }
                Row {
                    visible: !entry.waiting
                    x: page.tight ? 0 : parent.width * 0.46; y: page.tight ? 38 : 8; spacing: 5
                    Accessible.role: Accessible.StaticText; Accessible.name: entry.keys || "No keys"
                    Repeater {
                        model: entry.keys ? entry.keys.split(/\+(?=.)/) : []
                        Rectangle { required property string modelData; width: Math.max(30, cap.implicitWidth + 18); height: 30; radius: 9; color: Look.block
                            Words { id: cap; anchors.centerIn: parent; text: modelData; font.pixelSize: 14; font.weight: Font.Medium; wrapMode: Text.NoWrap; Accessible.ignored: true } }
                    }
                    Words { visible: !entry.keys; text: "None"; color: Look.soft; font.pixelSize: 15 }
                }
                Words { visible: entry.waiting; x: page.tight ? 0 : parent.width * 0.46; y: page.tight ? 41 : 12; width: change.x - x - 8; text: "Press the new keys"; color: Look.accent; font.weight: Font.DemiBold; font.pixelSize: 15; wrapMode: Text.NoWrap; elide: Text.ElideRight }
                T.Button {
                    id: change
                    objectName: "keys-" + entry.modelData.name
                    anchors { right: parent.right; verticalCenter: parent.verticalCenter }
                    text: entry.waiting ? "Cancel" : "Change"; implicitWidth: changeText.implicitWidth + 28; implicitHeight: 44
                    Accessible.name: entry.waiting ? "Keep the old keys" : "Change the keys for " + entry.modelData.title; Accessible.description: entry.waiting ? "Press the new keys now. Delete leaves it without any." : ""
                    onClicked: { page.problem = ""; if (entry.waiting) page.end(); else { page.waits = entry.modelData.name; Choices.listening = true; forceActiveFocus(Qt.TabFocusReason) } }
                    onActiveFocusChanged: if (!activeFocus && entry.waiting) page.end()
                    Keys.priority: Keys.BeforeItem
                    Keys.onPressed: event => {
                        if (!entry.waiting || event.key === Qt.Key_Tab || event.key === Qt.Key_Backtab || [Qt.Key_Control, Qt.Key_Shift, Qt.Key_Alt, Qt.Key_Meta, Qt.Key_AltGr].includes(event.key)) return
                        event.accepted = true
                        if (event.key === Qt.Key_Escape) { page.end(); return }
                        if (event.key === Qt.Key_Delete || event.key === Qt.Key_Backspace) { page.problem = Choices.setKeys(entry.modelData.name, ""); page.end(); return }
                        const name = page.named(event), m = event.modifiers
                        if (!name || !(m & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier)) && !/^F\d/.test(name)) { page.problem = "Use Ctrl or Alt together with another key, or one of the F keys."; return }
                        page.problem = Choices.setKeys(entry.modelData.name, (m & Qt.ControlModifier ? "Ctrl+" : "") + (m & Qt.AltModifier ? "Alt+" : "") + (m & Qt.ShiftModifier ? "Shift+" : "") + (m & Qt.MetaModifier ? "Meta+" : "") + name)
                        if (!page.problem) page.end()
                    }
                    contentItem: Item { Words { id: changeText; anchors.centerIn: parent; text: change.text; color: Look.accent; font.pixelSize: 15; font.weight: Font.DemiBold; wrapMode: Text.NoWrap; Accessible.ignored: true } }
                    background: Rectangle { radius: 14; color: "transparent"; border.width: change.visualFocus ? 2 : 0; border.color: Look.ink }
                }
                Rectangle { visible: !entry.last; anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Look.line }
            }
        }
    }
    Words { visible: page.problem !== ""; width: parent.width; topPadding: 10; text: page.problem; color: Look.warn; font.weight: Font.Medium; Accessible.role: Accessible.AlertMessage }
    Flow {
        width: parent.width; topPadding: 14; spacing: 16
        Push { objectName: "keysReset"; text: "Put all back"; enabled: Object.keys(Choices.own).length > 0; onClicked: { page.problem = ""; Choices.resetKeys() } }
        Words { width: Math.min(parent.width, 440); topPadding: 1; font.pixelSize: 15; lineHeight: 22; color: Look.soft; text: "“Stop everything” asks once before it stops. While you choose new keys, Delete leaves an action without any." }
    }
}
