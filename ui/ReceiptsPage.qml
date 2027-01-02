import QtQuick
import QtQuick.Dialogs
import QtQuick.Layouts
import QtQuick.Templates as T

ColumnLayout {
    id: page
    property bool narrow: false
    readonly property bool tight: width < 800
    property string grant: ""
    property string grantName: ""
    property string kind: "all"
    spacing: 0
    readonly property var list: owner.receipts.filter(r => (!grant || r.grant === grant) && (kind === "all" || (kind === "changed" ? r.changes : r.refused)) && (!search.text || (r.what + " " + r.how + " " + r.result).toLowerCase().includes(search.text.toLowerCase())))
    readonly property bool broken: owner.receiptState === "broken"
    function seek() { search.forceActiveFocus() }
    FolderDialog { id: folder; title: "Save a copy of the receipts"; onAccepted: owner.saveReceipts(selectedFolder) }
    Top {
        Layout.fillWidth: true; Layout.rightMargin: 12; Layout.bottomMargin: 22
        narrow: page.narrow
        title: "Receipts"
        below: page.grantName ? "For “" + page.grantName + "”." : "Everything that was asked for on this computer, and what came of it."
        Row {
            objectName: "receiptsComplete"
            visible: !page.broken && owner.receiptState === "intact"
            spacing: 10; anchors.verticalCenter: parent.verticalCenter
            Picture { name: "ok"; tint: Look.good; size: 24; anchors.verticalCenter: parent.verticalCenter }
            Words { text: "Complete. Nothing\nwas changed or removed"; color: Look.good; font.pixelSize: 15; lineHeight: 21; font.weight: Font.Medium; wrapMode: Text.NoWrap }
        }
        Hold {}
        Push { text: "Save a copy"; visible: owner.receiptState !== "none"; onClicked: folder.open() }
    }
    Rectangle {
        visible: page.broken
        Layout.fillWidth: true; Layout.rightMargin: 12; Layout.bottomMargin: 20
        implicitHeight: warning.implicitHeight + 32; radius: 26; color: Look.amber
        Column {
            id: warning
            x: 26; y: 16; width: parent.width - 52; spacing: 2
            Words { width: parent.width; text: "These receipts can’t be trusted"; color: "#0B2A30"; font.pixelSize: 20; font.weight: Font.DemiBold }
            Words { width: parent.width; text: owner.receiptTrouble + " What came before it is shown. If you did not do this, stop everything and look into it."; color: "#3A3520" }
        }
    }
    GridLayout {
        Layout.fillWidth: true; Layout.rightMargin: 12; Layout.bottomMargin: 20
        columns: page.narrow ? 1 : 2; columnSpacing: 12; rowSpacing: 8
        T.TextField {
            id: search
            objectName: "search"
            Layout.fillWidth: true; implicitHeight: 48
            leftPadding: 52; rightPadding: 16; verticalAlignment: TextInput.AlignVCenter
            maximumLength: 200
            color: Look.ink; font.family: Look.family; font.pixelSize: 16; selectByMouse: true
            selectionColor: Look.accent; selectedTextColor: Look.accentInk
            Accessible.name: "Search receipts"
            background: Rectangle { radius: 18; color: "transparent"; border.width: search.activeFocus ? 3 : 2; border.color: search.activeFocus ? Look.accent : Look.edge
                Picture { name: "find"; tint: Look.soft; x: 18; anchors.verticalCenter: parent.verticalCenter }
                Words { visible: search.text === ""; text: "Search receipts"; color: Look.soft; x: 52; anchors.verticalCenter: parent.verticalCenter; Accessible.ignored: true }
            }
        }
        Row {
            spacing: 4
            Repeater {
                model: [["all", "All"], ["changed", "Changed something"], ["refused", "Refused"]]
                T.Button {
                    id: chip
                    required property var modelData
                    readonly property bool on: page.kind === modelData[0]
                    text: modelData[1]; implicitHeight: 48; implicitWidth: chipText.implicitWidth + (page.narrow ? 24 : 36)
                    Accessible.checked: on; Accessible.name: text
                    onClicked: page.kind = modelData[0]
                    background: Rectangle { radius: 18; color: chip.on ? Look.chosen : "transparent"; border.width: chip.visualFocus ? 2 : 0; border.color: Look.ink }
                    contentItem: Item { Words { id: chipText; anchors.centerIn: parent; text: chip.text; font.pixelSize: 15; font.weight: chip.on ? Font.DemiBold : Font.Medium; wrapMode: Text.NoWrap; Accessible.ignored: true } }
                }
            }
        }
    }
    Push { visible: page.grant !== ""; text: "Show all receipts"; Layout.bottomMargin: 16; onClicked: { page.grant = ""; page.grantName = "" } }
    ListView {
        id: view
        objectName: "receiptList"
        Layout.fillWidth: true; Layout.fillHeight: true
        clip: true; boundsBehavior: Flickable.StopAtBounds; reuseItems: true
        model: page.list
        T.ScrollBar.vertical: Scroll {}
        delegate: Column {
            id: entry
            required property var modelData
            required property int index
            readonly property bool first: index === 0 || page.list[index - 1]?.day !== modelData.day
            readonly property bool last: index === page.list.length - 1 || page.list[index + 1]?.day !== modelData.day
            width: view.width - 12
            Words { visible: entry.first; text: entry.modelData.day; font.pixelSize: 14; lineHeight: 20; font.weight: Font.DemiBold; color: Look.accent; leftPadding: page.narrow ? 0 : 12; topPadding: entry.index ? 22 : 0; bottomPadding: 4; Accessible.role: Accessible.Heading }
            Item {
                width: parent.width; height: page.tight ? 68 : 39
                Words { visible: !page.tight; x: 12; y: 8; text: entry.modelData.time; font.pixelSize: 15; color: Look.soft; wrapMode: Text.NoWrap }
                Words {
                    x: page.tight ? page.narrow ? 0 : 12 : parent.width * 0.11 + 12; y: 8; width: page.tight ? outcome.x - x - 12 : parent.width * 0.34 - 24
                    text: Look.shown(entry.modelData.what); wrapMode: Text.NoWrap; elide: Text.ElideRight; font.weight: Font.Medium
                    font.family: entry.modelData.mono ? Look.mono : Look.family; font.pixelSize: entry.modelData.mono ? 15 : 16; lineHeight: 22
                }
                Words { x: page.tight ? page.narrow ? 0 : 12 : parent.width * 0.45 + 12; y: page.tight ? 34 : 8; width: page.tight ? parent.width - x : parent.width * 0.32 - 24; text: page.tight ? entry.modelData.time + ", " + entry.modelData.how : entry.modelData.how; font.pixelSize: page.tight ? 14 : 15; color: Look.soft; wrapMode: Text.NoWrap; elide: Text.ElideRight }
                Row {
                    id: outcome
                    x: page.tight ? parent.width - width : parent.width * 0.77 + 12; y: 8; spacing: 8
                    Picture { name: entry.modelData.mark; size: 20; tint: ({ ok: Look.good, no: Look.bad, hand: Look.warn, run: Look.accent })[entry.modelData.mark] }
                    Words { text: entry.modelData.result; font.pixelSize: 15; wrapMode: Text.NoWrap }
                }
                Rectangle { visible: !entry.last; anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Look.line }
            }
        }
        Words { visible: view.count === 0; x: page.narrow ? 0 : 12; width: parent.width - 24; text: owner.receipts.length ? "Nothing fits that." : "Nothing has been asked for yet."; color: Look.soft }
    }
}
