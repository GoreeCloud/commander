import QtQuick
import QtQuick.Layouts

// The heading of a page. What stands beside it moves below when the window is narrow.
GridLayout {
    id: top
    property string title
    property string below
    property bool narrow: false
    default property alias beside: side.data
    columns: narrow ? 1 : 2
    columnSpacing: 28; rowSpacing: 14
    Column {
        Layout.fillWidth: true
        spacing: 6
        Words { width: parent.width; text: top.title; font.pixelSize: top.narrow ? 26 : 32; lineHeight: top.narrow ? 33 : 40; font.weight: Font.Bold; font.letterSpacing: -0.5; Accessible.role: Accessible.Heading }
        Words { width: parent.width; text: top.below; color: Look.soft; visible: text !== "" }
    }
    Row { id: side; spacing: 24; Layout.alignment: top.narrow ? Qt.AlignLeft : Qt.AlignRight | Qt.AlignVCenter }
}
