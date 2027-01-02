import QtQuick

// Commander's own picture: someone asks, and the way to this computer is open, closed or interrupted.
Item {
    id: way
    property string state_: "open" // open, closed, broken
    property real unit: 1
    property color tone: Look.accent
    property color inner: Look.page
    property color dotTone: Look.dots
    property color hopTone: Look.hop
    implicitWidth: 200 * unit
    implicitHeight: 64 * unit
    Accessible.role: Accessible.Graphic
    Accessible.name: state_ === "open" ? "The way to this computer is open" : state_ === "closed" ? "The way to this computer is closed" : "The way to this computer is interrupted"
    Image {
        sourceSize: Qt.size(way.width, way.height); width: way.width; height: way.height
        source: "data:image/svg+xml;utf8," + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 64"><path d="M10 8h34a8 8 0 0 1 8 8v16a8 8 0 0 1-8 8H24l-11 10V40h-3a8 8 0 0 1-8-8V16a8 8 0 0 1 8-8z" fill="A"/><path d="M15 20h24M15 28h15" stroke="B" stroke-width="4" stroke-linecap="round"/><rect x="148" y="6" width="50" height="38" rx="8" fill="A"/><rect x="154" y="12" width="38" height="26" rx="3" fill="B"/><rect x="169" y="44" width="8" height="8" fill="A"/><rect x="159" y="51" width="28" height="6" rx="3" fill="A"/></svg>'.replace(/"A"/g, '"' + way.tone + '"').replace(/"B"/g, '"' + way.inner + '"'))
    }
    // The dots draw back to both sides when the way closes.
    property real gap: state_ === "open" ? 0 : state_ === "closed" ? 22 : 15
    Behavior on gap { enabled: !Look.still; NumberAnimation { duration: 450; easing.type: Easing.InOutCubic } }
    Repeater {
        model: 8
        Rectangle {
            required property int index
            readonly property real at: 65 + index * 10
            width: 4 * way.unit; height: width; radius: width / 2; color: way.dotTone
            x: (at - 2) * way.unit; y: 24 * way.unit
            opacity: Math.abs(at - 100) >= way.gap ? 1 : 0
        }
    }
    Image {
        id: arrow
        visible: way.state_ === "open"
        width: 16 * way.unit; height: 26 * way.unit; sourceSize: Qt.size(width, height)
        x: 59 * way.unit; y: 13 * way.unit
        source: "data:image/svg+xml;utf8," + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 26"><path d="M3 3l10 10-10 10" fill="none" stroke="' + way.hopTone + '" stroke-width="6" stroke-linecap="round" stroke-linejoin="round"/></svg>')
        SequentialAnimation {
            running: way.visible && way.state_ === "open" && !Look.still && Application.state === Qt.ApplicationActive
            loops: Animation.Infinite
            onStopped: { arrow.x = Qt.binding(() => 59 * way.unit); arrow.opacity = 1 }
            ParallelAnimation {
                NumberAnimation { target: arrow; property: "x"; from: 59 * way.unit; to: 125 * way.unit; duration: 2400; easing.type: Easing.InOutSine }
                SequentialAnimation {
                    NumberAnimation { target: arrow; property: "opacity"; from: 0; to: 1; duration: 360 }
                    PauseAnimation { duration: 1680 }
                    NumberAnimation { target: arrow; property: "opacity"; to: 0; duration: 360 }
                }
            }
        }
    }
    Rectangle {
        id: square
        width: 24 * way.unit; height: width; radius: 6 * way.unit; color: Look.amber
        x: 88 * way.unit
        y: (way.state_ === "closed" ? 14 : -20) * way.unit
        opacity: way.state_ === "closed" ? 1 : 0
        Behavior on y { enabled: !Look.still; NumberAnimation { duration: 600; easing.type: Easing.OutBack } }
        Behavior on opacity { enabled: !Look.still; NumberAnimation { duration: 250 } }
    }
    Picture { visible: way.state_ === "broken"; name: "no"; tint: Look.warn; size: Math.round(26 * way.unit); x: 87 * way.unit; y: 13 * way.unit }
}
