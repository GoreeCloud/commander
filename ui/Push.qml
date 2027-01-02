import QtQuick
import QtQuick.Templates as T

T.Button {
    id: push
    property string kind: "line" // line, main, bad, final, amber, deep, soft, plain
    property string picture
    readonly property var paint: ({
        line: ["transparent", Look.ink, Look.edge], main: [Look.accent, Look.accentInk, "transparent"], bad: ["transparent", Look.bad, Look.bad],
        final: ["#A3331C", "#FFFFFF", "transparent"], amber: [Look.amber, "#0B2A30", "transparent"], deep: [Look.deep, Look.mist, "transparent"], soft: [Look.chosen, Look.ink, "transparent"], plain: ["transparent", Look.ink, "transparent"]
    })[kind]
    implicitHeight: 48
    implicitWidth: row.implicitWidth + 44
    opacity: enabled ? 1 : 0.55
    Accessible.name: text
    background: Rectangle {
        radius: 18
        color: push.paint[0]
        border.width: push.paint[2] === "transparent" ? 0 : 2
        border.color: push.paint[2]
        Rectangle { anchors.fill: parent; radius: 18; color: push.paint[1]; opacity: push.down ? 0.16 : push.hovered ? 0.08 : 0 }
        Rectangle { anchors.fill: parent; anchors.margins: -4; radius: 22; color: "transparent"; border.width: 2; border.color: Look.ink; visible: push.visualFocus }
    }
    contentItem: Item {
        Row {
            id: row
            anchors.centerIn: parent
            spacing: 10
            Picture { visible: push.picture !== ""; name: push.picture; tint: push.paint[1]; size: 22; anchors.verticalCenter: parent.verticalCenter }
            Words { text: push.text; color: push.paint[1]; font.weight: Font.DemiBold; wrapMode: Text.NoWrap; anchors.verticalCenter: parent.verticalCenter; Accessible.ignored: true }
        }
    }
}
