import QtQuick
import QtQuick.Templates as T

Column {
    id: field
    property string label
    property string hint
    property bool secret: false
    property alias text: input.text
    property string picture
    property alias input: input
    property int most: 500
    signal accepted()
    spacing: 6
    Words { visible: field.label !== ""; width: parent.width; text: field.label; font.pixelSize: 14; lineHeight: 20; color: Look.soft; Accessible.ignored: true }
    T.TextField {
        id: input
        width: parent.width; implicitHeight: 48
        leftPadding: field.picture ? 44 : 18; rightPadding: 16; verticalAlignment: TextInput.AlignVCenter
        maximumLength: field.most; echoMode: field.secret ? TextInput.Password : TextInput.Normal
        inputMethodHints: field.secret ? Qt.ImhSensitiveData | Qt.ImhNoPredictiveText | Qt.ImhNoAutoUppercase : Qt.ImhNone
        color: Look.ink; font.family: Look.family; font.pixelSize: 16; selectByMouse: true
        selectionColor: Look.accent; selectedTextColor: Look.accentInk
        Accessible.name: field.label || field.hint
        onAccepted: field.accepted()
        background: Rectangle { radius: 18; color: "transparent"; border.width: input.activeFocus ? 3 : 2; border.color: input.activeFocus ? Look.accent : Look.edge
            Picture { visible: field.picture !== ""; name: field.picture; tint: Look.soft; x: 14; size: 20; anchors.verticalCenter: parent.verticalCenter }
            Words { visible: input.text === ""; width: parent.width - x - 12; text: field.hint; color: Look.soft; x: input.leftPadding; anchors.verticalCenter: parent.verticalCenter; wrapMode: Text.NoWrap; elide: Text.ElideRight; Accessible.ignored: true }
        }
    }
}
