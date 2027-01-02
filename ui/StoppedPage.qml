import QtQuick
import QtQuick.Templates as T

Flickable {
    id: page
    property bool narrow: false
    property bool closed: Look.still
    signal endedOnes()
    contentHeight: Math.max(height, column.implicitHeight + 40); clip: true; boundsBehavior: Flickable.StopAtBounds
    T.ScrollBar.vertical: Scroll {}
    Component.onCompleted: Qt.callLater(() => closed = true)
    Column {
        id: column
        x: page.narrow ? 0 : 28
        y: Math.max(20, (page.contentHeight - height) / 2 - (page.narrow ? 0 : 35))
        width: Math.min(620, page.width - x - 20)
        Way { state_: page.closed ? "closed" : "open"; unit: page.narrow ? 1.3 : 2 }
        Words { width: parent.width; topPadding: page.narrow ? 24 : 36; text: "Everything is stopped"; font.pixelSize: page.narrow ? 32 : 44; lineHeight: page.narrow ? 40 : 52; font.weight: Font.Bold; font.letterSpacing: -1; Accessible.role: Accessible.Heading }
        Words { width: parent.width; topPadding: 14; text: "Nobody can read, change or run anything on this computer through Commander. " + (owner.running.length ? "What was running is being ended." : "Nothing is running."); font.pixelSize: 18; lineHeight: 28; color: Look.soft }
        Flow {
            width: parent.width; spacing: 12; topPadding: 30
            Push { objectName: "turnOn"; text: owner.busy ? "Waiting for your password" : "Turn access on again"; kind: "main"; enabled: !owner.busy; onClicked: owner.turnOnAgain() }
            Push { text: "Show what ended"; onClicked: page.endedOnes() }
        }
        Words { width: parent.width; topPadding: 24; text: "Your phones, your list and every end date stay as they were. Turning access on again asks for your password on this computer."; font.pixelSize: 15; lineHeight: 23; color: Look.soft }
    }
}
