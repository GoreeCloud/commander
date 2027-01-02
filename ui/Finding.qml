import QtQuick

// A short finding beside a line: it is there, or it is missing.
Row {
    id: state
    property string text
    property bool good: true
    spacing: 8
    Picture { name: state.good ? "ok" : "hand"; tint: state.good ? Look.good : Look.warn; size: 20; anchors.verticalCenter: parent.verticalCenter }
    Words { text: state.text; color: state.good ? Look.good : Look.warn; font.pixelSize: 15; font.weight: Font.Medium; wrapMode: Text.NoWrap; anchors.verticalCenter: parent.verticalCenter }
}
