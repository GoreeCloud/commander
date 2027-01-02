import QtQuick

// Shows what is covered for as long as it is held.
Push {
    text: "Show"
    visible: Look.details === "cover"
    Accessible.description: "Hold to read the covered details"
    onPressedChanged: Look.peeking = pressed
    onVisibleChanged: Look.peeking = false
    Component.onDestruction: Look.peeking = false
}
