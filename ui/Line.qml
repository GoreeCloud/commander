import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T

// One line of a list: what it is, what it means, and what can be done about it. With "opens", the whole line is a button.
T.Button {
    id: line
    property string below
    property string picture
    property bool last: false
    property bool opens: false
    property bool stack: false
    default property alias beside: side.data
    width: parent ? parent.width : 300
    implicitHeight: row.implicitHeight + 26
    enabled: true
    focusPolicy: opens ? Qt.StrongFocus : Qt.NoFocus
    hoverEnabled: opens
    Accessible.role: opens ? Accessible.Button : Accessible.StaticText
    Accessible.name: below ? text + ". " + below : text
    contentItem: Item {
        GridLayout {
            id: row
            anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter }
            columns: line.stack ? 1 : 3; columnSpacing: 16; rowSpacing: 10
            Picture { visible: line.picture !== "" && !line.stack; name: line.picture; tint: Look.accent; size: 24 }
            Column {
                Layout.fillWidth: true
                Words { width: parent.width; text: line.text; font.pixelSize: 17; lineHeight: 24; font.weight: Font.Medium; Accessible.ignored: true }
                Words { visible: text !== ""; width: parent.width; text: line.below; font.pixelSize: 15; lineHeight: 22; color: Look.soft; Accessible.ignored: true }
            }
            Row { id: side; spacing: 12; Layout.alignment: Qt.AlignVCenter; Picture { visible: line.opens; name: "next"; tint: Look.edge; size: 22; anchors.verticalCenter: parent.verticalCenter } }
        }
    }
    background: Item {
        Rectangle { visible: !line.last; anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Look.line }
        Rectangle { anchors.fill: parent; anchors.leftMargin: -12; anchors.rightMargin: -12; radius: 16; color: Look.ink; opacity: line.opens ? line.down ? 0.1 : line.hovered ? 0.05 : 0 : 0 }
        Rectangle { anchors.fill: parent; anchors.leftMargin: -10; anchors.rightMargin: -10; radius: 16; color: "transparent"; border.width: 2; border.color: Look.ink; visible: line.visualFocus }
    }
}
