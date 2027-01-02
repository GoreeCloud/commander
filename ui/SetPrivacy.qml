import QtQuick

Column {
    id: page
    signal receipts()
    Words { width: parent.width; topPadding: 8; color: Look.soft; text: "Commander has no account, no advertising and no tracking. That is why there is no profile here." }
    Part { text: "Analytics on this computer" }
    Line { text: "Count how you use Commander"; below: "Only numbers, and only on this computer. No names, folders or commands."
        Toggle { objectName: "count"; Accessible.name: "Count how you use Commander"; checked: Tally.on; onToggled: Tally.turn(checked) } }
    Repeater {
        model: Tally.rows
        Item {
            required property var modelData
            required property int index
            width: page.width; height: 40
            Accessible.role: Accessible.StaticText; Accessible.name: modelData[0] + ": " + modelData[1]
            Words { anchors.verticalCenter: parent.verticalCenter; text: modelData[0]; Accessible.ignored: true }
            Words { anchors { right: parent.right; verticalCenter: parent.verticalCenter } text: modelData[1]; font.weight: Font.DemiBold; Accessible.ignored: true }
            Rectangle { visible: index < Tally.rows.length - 1; anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Look.line }
        }
    }
    Words { width: parent.width; topPadding: 10; bottomPadding: 14; font.pixelSize: 15; lineHeight: 22; color: Look.soft; text: (Tally.kept.since ? "Since " + new Date(Tally.kept.since + "T12:00:00").toLocaleDateString(Qt.locale("en_US"), "MMMM d, yyyy") + ". " : Tally.on ? "Nothing has been counted yet. " : "Counting is off. ") + "Nothing is sent to anyone." }
    Push { objectName: "countClear"; text: "Clear the numbers"; enabled: Tally.any; onClicked: Tally.clear() }
    Part { text: "What Commander keeps" }
    Line { text: "Receipts"; below: "They prove what happened, so the switch above does not change them."; last: true
        Push { text: "Open"; implicitHeight: 44; onClicked: page.receipts() } }
}
