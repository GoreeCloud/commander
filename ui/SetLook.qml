import QtQuick

Column {
    Part { text: "Light or dark"; topPadding: 14 }
    Repeater {
        model: [["auto", "Like the rest of the computer", "It changes together with your desktop."], ["light", "Light", "Always light."], ["dark", "Dark", "Always dark."]]
        Choice { required property var modelData; objectName: "look-" + modelData[0]; text: modelData[1]; below: modelData[2]; checked: Look.mode === modelData[0]; onClicked: Look.kept.mode = modelData[0] }
    }
    Part { text: "Movement" }
    Line { text: "Keep everything still"; below: "No movement in Commander, whatever your desktop says."; last: true
        Toggle { objectName: "look-still"; Accessible.name: "Keep everything still"; checked: Look.kept.still; onToggled: Look.kept.still = checked } }
}
