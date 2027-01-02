import QtQuick
import QtQuick.Templates as T

T.ScrollBar {
    id: bar
    visible: size < 0.999
    implicitWidth: 10
    padding: 2
    contentItem: Rectangle { implicitWidth: 6; radius: 3; color: Look.edge; opacity: bar.pressed ? 0.9 : bar.hovered ? 0.7 : 0.4 }
}
