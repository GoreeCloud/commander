import QtQuick
import QtQuick.Templates as T

// A few lines of the owner's own words.
Column {
    id: paper
    property string label
    property alias text: area.text
    property alias area: area
    spacing: 6
    Words { width: parent.width; text: paper.label; font.pixelSize: 14; lineHeight: 20; color: Look.soft; Accessible.ignored: true }
    Rectangle {
        width: parent.width; height: Math.max(84, Math.min(180, area.implicitHeight)); radius: 18; color: "transparent"; border.width: area.activeFocus ? 3 : 2; border.color: area.activeFocus ? Look.accent : Look.edge
        Flickable {
            anchors.fill: parent; anchors.margins: 4; clip: true; boundsBehavior: Flickable.StopAtBounds
            T.ScrollBar.vertical: Scroll {}
            T.TextArea.flickable: T.TextArea {
                id: area
                padding: 12; wrapMode: TextEdit.Wrap; textFormat: TextEdit.PlainText
                color: Look.ink; font.family: Look.family; font.pixelSize: 16; selectByMouse: true
                selectionColor: Look.accent; selectedTextColor: Look.accentInk
                Accessible.name: paper.label
                // Tab moves on, as everywhere else in the app.
                KeyNavigation.priority: KeyNavigation.BeforeItem
                KeyNavigation.tab: nextItemInFocusChain(true)
                onTextChanged: if (length > 8000) remove(8000, length)
            }
        }
    }
}
