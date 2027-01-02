import QtQuick

Column {
    Words { width: parent.width; topPadding: 8; bottomPadding: 6; color: Look.soft; text: "Short messages on this computer while Commander is open. Names of folders and commands stay out of them." }
    Repeater {
        model: [["starts", "A command starts"], ["ended", "A command has ended"], ["refused", "Something was refused"], ["soon", "A permission ends within 3 days"], ["link", "The link to Mesh has stopped"]]
        Line { id: line; required property var modelData; text: modelData[1]
            Toggle { objectName: "note-" + line.modelData[0]; Accessible.name: line.modelData[1]; checked: notes.on[line.modelData[0]] === true; onToggled: notes.choose(line.modelData[0], checked) } }
    }
    Line { text: "The receipts can’t be trusted"; below: "This one is always on."; last: true; Picture { name: "lock"; tint: Look.accent; size: 22; x: 17 } }
    Part { text: "Also on other devices" }
    Line {
        text: "GoreeCloud Notify"; last: true
        below: notes.trouble || (notes.others === "none" ? "Its sender is not set up on this computer." : notes.others === "on" ? "Connected. Commander sends the same messages there." : notes.others === "asking" ? "A test message is on its way." : "Not connected. Connecting sends one test message.")
        Push { objectName: "noteConnect"; visible: notes.others !== "none"; enabled: notes.others !== "asking"; implicitHeight: 44; text: notes.others === "on" ? "Disconnect" : "Connect"; onClicked: notes.others === "on" ? notes.disconnectOthers() : notes.connectOthers() }
    }
}
