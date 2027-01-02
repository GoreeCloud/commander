import QtQuick
import QtQuick.Templates as T

T.Switch {
    id: toggle
    implicitWidth: 56; implicitHeight: 44
    Accessible.role: Accessible.CheckBox
    indicator: Rectangle {
        y: 6; width: 56; height: 32; radius: 16; color: toggle.checked ? Look.accent : "transparent"; border.width: 2; border.color: toggle.checked ? Look.accent : Look.edge
        Rectangle { y: 6; x: toggle.checked ? 30 : 6; width: 20; height: 20; radius: 10; color: toggle.checked ? Look.accentInk : Look.edge; Behavior on x { enabled: !Look.still; NumberAnimation { duration: 140; easing.type: Easing.OutCubic } } }
    }
    background: Rectangle { x: -4; y: 2; width: 64; height: 40; radius: 20; color: "transparent"; border.width: 2; border.color: Look.ink; visible: toggle.visualFocus }
}
