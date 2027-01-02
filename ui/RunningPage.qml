import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T

Flickable {
    id: page
    property bool narrow: false
    property int before: 0
    contentHeight: column.implicitHeight + 12; clip: true; boundsBehavior: Flickable.StopAtBounds
    T.ScrollBar.vertical: Scroll {}
    readonly property int count: owner.running.length
    onCountChanged: { if (count === 0 && before > 0) slip.play(); before = count }
    Component.onCompleted: before = count
    Column {
        id: column
        width: page.width - 12
        Top {
            width: parent.width; narrow: page.narrow;
            title: page.count === 0 ? "Nothing is running" : page.count === 1 ? "One command is running" : page.count + " commands are running"
            below: page.count ? "Outside the sandbox, with the rights of your account." : "Commands that you approve on your phone appear here while they run."
            Hold {}
        }
        Item { width: 1; height: 22 }
        Slip { id: slip; visible: page.count === 0; good: owner.ended.length > 0 && owner.ended[0].mark === "ok" }
        Repeater {
            model: owner.running
            Rectangle {
                id: band
                required property var modelData
                width: column.width; height: inside.implicitHeight + 54; radius: 26; color: Look.teal
                objectName: "runningBand"
                Column {
                    id: inside
                    x: 30; y: 28; width: parent.width - 60
                    Item {
                        width: parent.width; height: Math.max(words.implicitHeight, page.narrow ? 0 : 80)
                        Column {
                            id: words
                            width: parent.width - (page.narrow ? 0 : 212); spacing: 8
                            Words { width: parent.width; text: Look.shown(band.modelData.command); color: Look.mist; font.family: Look.mono; font.pixelSize: page.narrow ? 20 : 26; font.weight: Font.Medium; lineHeight: page.narrow ? 29 : 36; wrapMode: Text.WrapAnywhere; maximumLineCount: 6; elide: Text.ElideRight }
                            Words { width: parent.width; text: band.modelData.who + "’s reason, not checked: “" + Look.shown(band.modelData.reason) + "”"; color: "#CFE6E6" }
                        }
                        Row {
                            visible: !page.narrow
                            anchors.right: parent.right
                            Repeater {
                                model: ["#1D616C", "#1D616C", "#FFC04D"]
                                Image {
                                    required property string modelData
                                    sourceSize: Qt.size(57, 80); width: 57; height: 80
                                    source: "data:image/svg+xml;utf8," + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 56"><path d="M10 6l22 22-22 22" fill="none" stroke="' + modelData + '" stroke-width="12" stroke-linecap="round" stroke-linejoin="round"/></svg>')
                                }
                            }
                        }
                    }
                    Item { width: 1; height: 20 }
                    Flow {
                        width: parent.width; spacing: page.narrow ? 16 : 40
                        Repeater {
                            model: [["Started in", Look.shown(band.modelData.place)], ["Approved", band.modelData.approved + " on " + band.modelData.by], ["Stops by itself", band.modelData.stops]]
                            Column {
                                required property var modelData
                                Words { text: modelData[0]; color: "#CFE6E6"; font.pixelSize: 14; lineHeight: 20; wrapMode: Text.NoWrap }
                                Words { text: modelData[1]; color: Look.mist; wrapMode: Text.NoWrap }
                            }
                        }
                    }
                    Item { width: 1; height: 18 }
                    Rectangle {
                        width: parent.width; height: 8; radius: 4; color: "#1D616C"
                        Accessible.role: Accessible.ProgressBar; Accessible.name: band.modelData.ran
                        Rectangle { width: Math.max(8, parent.width * band.modelData.part); height: 8; radius: 4; color: Look.amber }
                    }
                    Item { width: 1; height: 18 }
                    Item {
                        width: parent.width; height: 48
                        Words { anchors { left: parent.left; right: stop.left; rightMargin: 12; verticalCenter: parent.verticalCenter } text: band.modelData.stopping ? "It is being stopped." : band.modelData.ran; color: Look.mist }
                        Push { id: stop; objectName: "stopOne"; anchors.right: parent.right; text: band.modelData.stopping ? "Stopping" : "Stop it"; kind: "amber"; picture: "stop"; enabled: !band.modelData.stopping; onClicked: if (owner.stopCommand(band.modelData.name)) Tally.add("stopped") }
                    }
                }
            }
        }
        Words { visible: owner.ended.length > 0; text: "Ended"; topPadding: 28; bottomPadding: 4; leftPadding: page.narrow ? 0 : 12; font.pixelSize: 14; font.weight: Font.DemiBold; color: Look.accent; Accessible.role: Accessible.Heading }
        Repeater {
            model: owner.ended.slice(0, 20)
            Item {
                id: entry
                required property var modelData
                required property int index
                width: column.width; height: page.narrow ? 74 : 39
                Rectangle { visible: entry.index > 0; width: parent.width; height: 1; color: Look.line }
                Words { id: what; x: page.narrow ? 0 : 12; y: page.narrow ? 8 : 8; width: page.narrow ? parent.width : parent.width * 0.34 - 12; text: Look.shown(entry.modelData.command); font.family: Look.mono; font.pixelSize: 15; font.weight: Font.Medium; wrapMode: Text.NoWrap; elide: Text.ElideRight }
                Words { x: page.narrow ? 0 : parent.width * 0.34 + 12; y: page.narrow ? 36 : 8; text: entry.modelData.when; font.pixelSize: 15; color: Look.soft; wrapMode: Text.NoWrap }
                Row {
                    x: page.narrow ? parent.width - width : parent.width * 0.7 + 12; y: page.narrow ? 36 : 8; spacing: 8
                    Picture { name: entry.modelData.mark; size: 20; tint: entry.modelData.mark === "ok" ? Look.good : entry.modelData.mark === "hand" ? Look.warn : Look.bad }
                    Words { text: entry.modelData.result; font.pixelSize: 15; wrapMode: Text.NoWrap }
                }
            }
        }
    }
}
