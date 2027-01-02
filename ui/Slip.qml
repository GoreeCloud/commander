import QtQuick

// A command has ended: its receipt slides out, and the check is drawn.
Item {
    id: slip
    property bool good: true
    implicitWidth: 190; implicitHeight: 170
    Accessible.ignored: true
    function play() { if (!Look.still) move.restart() }
    Item {
        x: 40; y: 74; width: 110; height: 96; clip: true
        Image {
            id: paper
            x: 18; y: -8; width: 74; height: 92; sourceSize: Qt.size(74, 92)
            source: "data:image/svg+xml;utf8," + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 74 92"><path d="M0 0h74v92l-12-8-12 8-13-8-13 8-12-8-12 8z" fill="' + Look.block + '"/><path d="M14 26h46" stroke="' + Look.edge + '" stroke-width="5" stroke-linecap="round"/></svg>')
            Item {
                id: mark
                x: 17; y: 40; width: 40; height: 34; clip: true
                Picture { name: slip.good ? "ok" : "hand"; tint: slip.good ? Look.good : Look.warn; size: 34; x: 3 }
            }
        }
    }
    Rectangle { x: 20; y: 8; width: 150; height: 70; radius: 16; color: Look.accent
        Rectangle { x: 12; y: 12; width: 126; height: 40; radius: 6; color: Look.page }
        Rectangle { x: 26; y: 58; width: 98; height: 6; radius: 3; color: Look.tabInk }
    }
    SequentialAnimation {
        id: move
        PropertyAction { target: mark; property: "width"; value: 0 }
        NumberAnimation { target: paper; property: "y"; from: -92; to: -8; duration: 900; easing.type: Easing.OutCubic }
        NumberAnimation { target: mark; property: "width"; to: 40; duration: 350; easing.type: Easing.OutQuad }
    }
}
