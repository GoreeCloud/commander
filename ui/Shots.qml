import QtQuick

// What a picture of the window may contain. The same three answers in the guide and in Settings.
Column {
    Repeater {
        model: [["cover", "Cover private details", "Folder names and commands are covered. Hold Show to read them."], ["session", "Show them until I leave Commander", "They are covered again the next time you open it."], ["always", "Always show them", "Every screenshot, recording and shared screen can contain them."]]
        Choice { required property var modelData; objectName: "shots-" + modelData[0]; width: parent.width; text: modelData[1]; below: modelData[2]; checked: Look.details === modelData[0]; onClicked: Look.choose(modelData[0]) }
    }
}
