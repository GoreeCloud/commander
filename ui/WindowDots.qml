import QtQuick
import QtQuick.Templates as T

// GoreeCloud's three window controls: close, minimize, maximize.
Row {
    id: dots
    required property var target
    property bool onDark: Look.dark
    Repeater {
        model: [["Close window", dots.onDark ? "#F16C82" : "#B62F4B"], ["Minimize window", dots.onDark ? "#F0B64C" : "#9C5F13"], [dots.target?.visibility === Window.Maximized ? "Restore window" : "Maximize window", dots.onDark ? "#45CBC1" : "#087E78"]]
        T.Button {
            id: dot
            required property var modelData
            required property int index
            implicitWidth: 44; implicitHeight: 44
            Accessible.name: modelData[0]
            onClicked: index === 0 ? dots.target.close() : index === 1 ? dots.target.showMinimized() : dots.target?.visibility === Window.Maximized ? dots.target.showNormal() : dots.target.showMaximized()
            background: Item {
                Rectangle { anchors.centerIn: parent; width: 18; height: 18; radius: 9; color: dot.modelData[1]; opacity: dot.down ? 0.6 : dot.hovered ? 0.85 : 1 }
                Rectangle { anchors.centerIn: parent; width: 32; height: 32; radius: 16; color: "transparent"; border.width: 2; border.color: dots.onDark ? Look.mist : Look.ink; visible: dot.visualFocus }
            }
        }
    }
}
