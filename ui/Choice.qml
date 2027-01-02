import QtQuick
import QtQuick.Templates as T

// One of several answers, with a line that says what it means.
T.RadioButton {
    id: option
    property string below
    property bool last: false
    width: parent ? parent.width : 300; implicitHeight: words.implicitHeight + 28
    opacity: enabled ? 1 : 0.6
    Accessible.name: text; Accessible.description: below
    indicator: Rectangle {
        y: 15; width: 22; height: 22; radius: 11; color: "transparent"; border.width: 2; border.color: option.checked ? Look.accent : Look.edge
        Rectangle { anchors.centerIn: parent; width: 12; height: 12; radius: 6; color: Look.accent; visible: option.checked }
    }
    contentItem: Item {
        Column {
            id: words
            x: 38; y: 14; width: parent.width - 38
            Words { width: parent.width; text: option.text; font.pixelSize: 17; lineHeight: 24; font.weight: option.checked ? Font.DemiBold : Font.Medium; Accessible.ignored: true }
            Words { visible: text !== ""; width: parent.width; text: option.below; font.pixelSize: 15; lineHeight: 22; color: Look.soft; Accessible.ignored: true }
        }
    }
    background: Item {
        Rectangle { visible: !option.last; anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Look.line }
        Rectangle { anchors.fill: parent; anchors.margins: 3; anchors.leftMargin: 28; radius: 12; color: "transparent"; border.width: 2; border.color: Look.ink; visible: option.visualFocus }
    }
}
