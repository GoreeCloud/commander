import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T

Flickable {
    id: page
    property bool narrow: false
    contentHeight: column.implicitHeight + 20; clip: true; boundsBehavior: Flickable.StopAtBounds
    T.ScrollBar.vertical: Scroll {}
    Column {
        id: column
        width: page.width - 12
        Top { width: parent.width; narrow: page.narrow; title: "Settings"; below: "For Commander on this computer." }
        Item { width: 1; height: 22 }
        Column {
            width: Math.min(680, parent.width)
            Words { width: parent.width; text: "Screenshots"; font.pixelSize: 22; lineHeight: 28; font.weight: Font.DemiBold; topPadding: 6; Accessible.role: Accessible.Heading }
            Words { width: parent.width; topPadding: 8; bottomPadding: 8; color: Look.soft; text: "Receipts can show private folder names and commands. You decide what a picture of this window may contain." }
            Repeater {
                model: [["cover", "Cover private details", "Folder names and commands are covered. Hold Show to read them."], ["session", "Show them until I leave Commander", "They are covered again the next time you open it."], ["always", "Always show them", "Every screenshot, recording and shared screen can contain them."]]
                T.RadioButton {
                    id: option
                    required property var modelData
                    required property int index
                    objectName: "shots-" + modelData[0]
                    width: column.width > 680 ? 680 : column.width; implicitHeight: words.implicitHeight + 32
                    checked: Look.details === modelData[0]
                    Accessible.name: modelData[1]; Accessible.description: modelData[2]
                    onClicked: Look.choose(modelData[0])
                    indicator: Rectangle {
                        x: 0; y: 18; width: 22; height: 22; radius: 11; color: "transparent"; border.width: 2; border.color: option.checked ? Look.accent : Look.edge
                        Rectangle { anchors.centerIn: parent; width: 12; height: 12; radius: 6; color: Look.accent; visible: option.checked }
                    }
                    contentItem: Item {
                        Column {
                            id: words
                            x: 38; y: 16; width: parent.width - 38
                            Words { width: parent.width; text: option.modelData[1]; font.pixelSize: 17; lineHeight: 25; font.weight: option.checked ? Font.DemiBold : Font.Medium; Accessible.ignored: true }
                            Words { width: parent.width; text: option.modelData[2]; font.pixelSize: 15; lineHeight: 22; color: Look.soft; Accessible.ignored: true }
                        }
                    }
                    background: Item {
                        Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Look.line }
                        Rectangle { anchors.fill: parent; anchors.margins: 3; anchors.leftMargin: 28; radius: 12; color: "transparent"; border.width: 2; border.color: Look.ink; visible: option.visualFocus }
                    }
                }
            }
            Item { width: 1; height: 22 }
            Rectangle {
                visible: owner.ended.length > 0
                width: parent.width; height: 72; radius: 18; color: Look.block
                Words { anchors { left: parent.left; leftMargin: 20; right: show.left; rightMargin: 12; verticalCenter: parent.verticalCenter } text: owner.ended.length ? owner.ended[0].when + ": " + Look.shown(owner.ended[0].command) : ""; wrapMode: Text.NoWrap; elide: Text.ElideRight }
                Hold { id: show; kind: "main"; anchors { right: parent.right; rightMargin: 14; verticalCenter: parent.verticalCenter } }
            }
            Words { width: parent.width; topPadding: 18; font.pixelSize: 15; lineHeight: 23; color: Look.soft; text: "On Linux, an app can’t reliably block screenshots. That is why Commander covers the details instead." }
        }
    }
}
