import QtQuick

Column {
    Words { width: parent.width; topPadding: 8; bottomPadding: 6; color: Look.soft; text: "Receipts can show private folder names and commands. You decide what a picture of this window may contain." }
    Shots { width: parent.width }
    Item { width: 1; height: 22 }
    Rectangle {
        visible: owner.ended.length > 0
        width: parent.width; height: 72; radius: 18; color: Look.block
        Words { anchors { left: parent.left; leftMargin: 20; right: show.left; rightMargin: 12; verticalCenter: parent.verticalCenter } text: owner.ended.length ? owner.ended[0].when + ": " + Look.shown(owner.ended[0].command) : ""; wrapMode: Text.NoWrap; elide: Text.ElideRight }
        Hold { id: show; kind: "main"; anchors { right: parent.right; rightMargin: 14; verticalCenter: parent.verticalCenter } }
    }
    Words { width: parent.width; topPadding: 18; font.pixelSize: 15; lineHeight: 23; color: Look.soft; text: "On Linux, an app can’t reliably block screenshots. That is why Commander covers the details instead." }
}
