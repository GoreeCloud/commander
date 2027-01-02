import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T

Item {
    id: page
    property bool narrow: false
    property bool wide: true
    // Not enough room for the list and the details side by side.
    readonly property bool single: width < 860
    property string who: ""
    property string picked: ""
    property bool asking: false
    property string news: ""
    signal give()
    signal heard()
    signal receipts(string grant, string name)
    readonly property var all: owner.permissions
    readonly property var mesh: all.filter(p => p.who === "mesh")
    readonly property var local: all.filter(p => p.who === "local")
    readonly property string side: who || (mesh.length ? "mesh" : "local")
    readonly property var list: side === "mesh" ? mesh : local
    readonly property var current: list.find(p => p.key === picked) ?? (single ? null : list[0] ?? null)
    readonly property int live: list.filter(p => p.group !== "ended").length
    readonly property int waits: list.filter(p => p.group === "phone").length
    readonly property bool down: owner.link === "down"
    readonly property var headings: ({ phone: "Waits for your phone every time", here: "Waits for you at this computer", once: "Happens at once, and can be undone", self: "Happens by itself, and changes nothing", ended: "Has ended by itself" })
    function where(p) { return "In " + Look.shown(p.place) + (p.note ? ". " + p.note : "") }
    onCurrentChanged: asking = false

    ColumnLayout {
        anchors.fill: parent
        spacing: 0
        visible: !(page.single && page.current)
        Top {
            Layout.fillWidth: true; Layout.rightMargin: 12; Layout.bottomMargin: page.narrow ? 16 : 22
            narrow: page.narrow
            title: page.down ? owner.client + " can’t reach this computer" : page.side === "mesh" ? owner.client + " may use this computer" : "Programs may use this computer"
            below: page.down ? "Nobody can ask for anything until the link works again." : page.live + (page.live === 1 ? " permission" : " permissions") + (page.waits ? ". " + page.waits + " of them " + (page.waits === 1 ? "waits" : "wait") + " for your phone every time." : ".")
            Way { visible: page.wide || page.narrow; state_: page.down ? "broken" : "open"; unit: 0.75; anchors.verticalCenter: parent.verticalCenter }
            Push { objectName: "giveAccess"; visible: !page.narrow && !page.down; text: "Give access"; onClicked: page.give() }
            Push { objectName: "stopAll"; text: "Stop everything"; kind: "amber"; picture: "stop"; onClicked: if (owner.stopEverything()) Tally.add("stoppedAll") }
        }
        Rectangle {
            visible: page.down
            Layout.fillWidth: true; Layout.rightMargin: 12; Layout.bottomMargin: 10
            implicitHeight: Math.max(76, downText.implicitHeight + 28); radius: 26; color: Look.amber
            Column {
                id: downText
                anchors { left: parent.left; leftMargin: 26; right: again.left; rightMargin: 20; verticalCenter: parent.verticalCenter }
                spacing: 2
                Words { width: parent.width; text: "The link to Mesh has stopped"; color: "#0B2A30"; font.pixelSize: 20; font.weight: Font.DemiBold }
                Words { width: parent.width; text: "Nothing that you allowed has changed."; color: "#3A3520" }
            }
            Push { id: again; objectName: "startLink"; anchors { right: parent.right; rightMargin: 16; verticalCenter: parent.verticalCenter } text: "Start it again"; kind: "deep"; enabled: !owner.busy; onClicked: owner.startLink() }
        }
        RowLayout {
            Layout.fillWidth: true; Layout.fillHeight: true
            spacing: 28
            ColumnLayout {
                Layout.fillWidth: true; Layout.fillHeight: true
                spacing: 0
                Item {
                    visible: page.mesh.length > 0 && page.local.length > 0
                    Layout.fillWidth: true; implicitHeight: 45; Layout.bottomMargin: 14
                    Rectangle { anchors { left: parent.left; right: parent.right; bottom: parent.bottom } height: 1; color: Look.line }
                    Row {
                        spacing: 24
                        Repeater {
                            model: [["mesh", owner.client], ["local", "Programs on this computer"]]
                            T.Button {
                                id: tab
                                required property var modelData
                                readonly property bool on: page.side === modelData[0]
                                text: modelData[1]
                                implicitWidth: label.implicitWidth + 4; implicitHeight: 45
                                Accessible.role: Accessible.PageTab; Accessible.name: text; Accessible.checked: on
                                onClicked: { page.who = modelData[0]; page.picked = "" }
                                contentItem: Item { Words { id: label; anchors.centerIn: parent; text: tab.text; font.pixelSize: 15; font.weight: tab.on ? Font.DemiBold : Font.Medium; color: tab.on ? Look.ink : Look.soft; wrapMode: Text.NoWrap; Accessible.ignored: true } }
                                background: Item {
                                    Rectangle { anchors { left: parent.left; right: parent.right; bottom: parent.bottom } height: 3; color: Look.accent; visible: tab.on }
                                    Rectangle { anchors.fill: parent; anchors.margins: 2; radius: 10; color: "transparent"; border.width: 2; border.color: Look.ink; visible: tab.visualFocus }
                                }
                            }
                        }
                    }
                }
                Rectangle {
                    visible: page.news !== ""
                    Layout.fillWidth: true; Layout.rightMargin: 12; Layout.bottomMargin: 14
                    implicitHeight: Math.max(64, newsText.implicitHeight + 28); radius: 22; color: Look.block
                    Accessible.role: Accessible.AlertMessage; Accessible.name: page.news
                    Picture { x: 20; name: "ok"; tint: Look.good; size: 26; anchors.verticalCenter: parent.verticalCenter }
                    Words { id: newsText; anchors { left: parent.left; leftMargin: 60; right: newsOk.left; rightMargin: 8; verticalCenter: parent.verticalCenter } objectName: "news"; text: page.news; lineHeight: 23; font.weight: Font.Medium }
                    Push { id: newsOk; objectName: "newsOk"; kind: "plain"; text: "OK"; implicitHeight: 44; anchors { right: parent.right; rightMargin: 8; verticalCenter: parent.verticalCenter } onClicked: page.heard() }
                }
                Flickable {
                    id: flick
                    Layout.fillWidth: true; Layout.fillHeight: true
                    contentHeight: column.implicitHeight; clip: true; boundsBehavior: Flickable.StopAtBounds
                    T.ScrollBar.vertical: Scroll {}
                    Column {
                        id: column
                        objectName: "permissionList"
                        width: flick.width - 12
                        Repeater {
                            model: page.list
                            Column {
                                id: entry
                                required property var modelData
                                required property int index
                                readonly property bool first: index === 0 || page.list[index - 1].group !== modelData.group
                                readonly property bool last: index === page.list.length - 1 || page.list[index + 1].group !== modelData.group
                                readonly property bool on: !page.single && page.current !== null && page.current.key === modelData.key
                                width: column.width
                                Words { visible: entry.first; text: page.headings[entry.modelData.group]; font.pixelSize: 14; font.weight: Font.DemiBold; color: Look.accent; leftPadding: page.narrow ? 0 : 12; topPadding: entry.index ? 16 : 0; bottomPadding: 4; Accessible.role: Accessible.Heading }
                                T.Button {
                                    id: row
                                    objectName: "row-" + entry.modelData.id
                                    width: parent.width; implicitHeight: 59
                                    text: entry.modelData.title
                                    Accessible.name: text + ". " + (entry.modelData.warn || page.where(entry.modelData)) + ", " + entry.modelData.until
                                    Accessible.checked: entry.on
                                    onClicked: page.picked = entry.modelData.key
                                    background: Item {
                                        Rectangle { anchors.fill: parent; radius: 16; color: entry.on ? Look.chosen : Look.ink; opacity: entry.on ? 1 : row.down ? 0.1 : row.hovered ? 0.05 : 0 }
                                        Rectangle { visible: !entry.last && !entry.on; anchors { left: parent.left; right: parent.right; bottom: parent.bottom } height: 1; color: Look.line }
                                        Rectangle { anchors.fill: parent; radius: 16; color: "transparent"; border.width: 2; border.color: Look.ink; visible: row.visualFocus }
                                    }
                                    contentItem: RowLayout {
                                        spacing: 12
                                        Column {
                                            Layout.fillWidth: true; Layout.leftMargin: page.narrow ? 0 : 12
                                            Words { width: parent.width; text: entry.modelData.title; lineHeight: 22; font.weight: entry.on ? Font.DemiBold : Font.Medium; elide: Text.ElideRight; wrapMode: Text.NoWrap; Accessible.ignored: true }
                                            Words {
                                                width: parent.width; lineHeight: 20; font.pixelSize: 14; elide: Text.ElideRight; wrapMode: Text.NoWrap; Accessible.ignored: true
                                                text: entry.modelData.warn || page.where(entry.modelData)
                                                color: entry.modelData.warn ? Look.warn : entry.on ? Look.chosenSoft : Look.soft
                                                font.weight: entry.modelData.warn ? Font.Medium : Font.Normal
                                            }
                                        }
                                        Words { visible: !page.narrow; Layout.preferredWidth: 158; text: entry.modelData.until; font.pixelSize: 14; color: entry.on ? Look.chosenSoft : Look.soft; wrapMode: Text.NoWrap; Accessible.ignored: true }
                                        Picture { visible: page.single; Layout.rightMargin: page.narrow ? 0 : 12; name: "next"; tint: Look.edge; size: 18 }
                                    }
                                }
                            }
                        }
                        Item { visible: page.narrow; width: 1; height: 18 }
                        Push { objectName: "giveAccessSmall"; visible: page.narrow && !page.down; text: "Give access"; width: parent.width; onClicked: page.give() }
                    }
                }
            }
            Loader { active: !page.single && page.current !== null && !page.down; visible: active; Layout.preferredWidth: 316; Layout.fillHeight: true; sourceComponent: detail }
        }
    }
    Loader { anchors.fill: parent; active: page.single && page.current !== null; sourceComponent: detail }

    Component {
        id: detail
        Item {
            id: pane
            readonly property var it: page.current ?? ({ title: "", key: "", phones: [], details: [] })
            readonly property var mine: owner.running.filter(r => it.receipts === "receipts-run-ask.jsonl" && r.grant === it.id)
            Rectangle { visible: !page.single; width: 1; height: parent.height; color: Look.line }
            ColumnLayout {
                anchors.fill: parent; anchors.leftMargin: page.single ? 0 : 28; anchors.rightMargin: 12; anchors.topMargin: 4; anchors.bottomMargin: 8
                spacing: 0
                Push { visible: page.single; objectName: "back"; text: "Back"; picture: "back"; Layout.bottomMargin: 16; onClicked: page.picked = "" }
                Words { Layout.fillWidth: true; text: page.asking ? "End “" + pane.it.title + "”?" : pane.it.title; font.pixelSize: 22; lineHeight: 28; font.weight: Font.DemiBold; Accessible.role: Accessible.Heading }
                Flickable {
                    id: facts
                    Layout.fillWidth: true; Layout.fillHeight: true; Layout.topMargin: 12; Layout.bottomMargin: 12; Layout.rightMargin: -12
                    contentHeight: factList.implicitHeight; clip: true; boundsBehavior: Flickable.StopAtBounds
                    T.ScrollBar.vertical: Scroll {}
                    Column {
                        id: factList
                        width: facts.width - 12
                        Repeater {
                            model: page.asking ? [] : [["It can", pane.it.can], ["Undo", pane.it.undo], ["Who decides", (pane.it.phones ?? []).join("\n")], ["Where", page.single ? Look.shown(pane.it.place ?? "") : ""], ["Used so far", pane.it.used], ["Ends by itself", pane.it.untilLong], ["Its name for Mesh", pane.it.who === "mesh" ? Look.shown(pane.it.id ?? "") : ""], ["Also on its list", (pane.it.details ?? []).join(", ")]].filter(f => f[1])
                            Column {
                                required property var modelData
                                required property int index
                                width: factList.width
                                Rectangle { visible: index > 0; width: parent.width; height: 1; color: Look.line }
                                Words { width: parent.width; text: modelData[0]; font.pixelSize: 14; lineHeight: 20; color: Look.soft; topPadding: index ? 11 : 0 }
                                Words { width: parent.width; text: modelData[1]; lineHeight: 23; bottomPadding: 11 }
                            }
                        }
                        Column {
                            visible: page.asking
                            width: factList.width; spacing: 14
                            Words { width: parent.width; text: (pane.it.who === "mesh" ? owner.client : "Programs here") + " can’t use this any more. Nothing that is done is undone." }
                            Words { visible: pane.mine.length > 0; width: parent.width; text: (pane.mine.length === 1 ? "One command is running. It is stopped too:" : pane.mine.length + " commands are running. They are stopped too:") }
                            Repeater {
                                model: page.asking ? pane.mine : []
                                Rectangle {
                                    required property var modelData
                                    width: factList.width; height: commandText.implicitHeight + 24; radius: 14; color: Look.block
                                    Words { id: commandText; x: 14; y: 12; width: parent.width - 28; text: Look.shown(modelData.command); font.family: Look.mono; font.pixelSize: 15; font.weight: Font.Medium }
                                }
                            }
                            Words { width: parent.width; color: Look.soft; readonly property int rest: page.all.length - 1; text: rest === 0 ? "It is the last one." : rest === 1 ? "The other permission stays." : "The other " + rest + " permissions stay." }
                        }
                    }
                }
                Push { visible: !page.asking; Layout.fillWidth: true; text: "Show its receipts"; onClicked: page.receipts(pane.it.id, pane.it.title) }
                Push { visible: !page.asking; objectName: "endAsk"; Layout.fillWidth: true; Layout.topMargin: 10; text: "End this permission"; kind: "bad"; onClicked: page.asking = true }
                Push { visible: page.asking; Layout.fillWidth: true; text: "Keep it"; onClicked: page.asking = false }
                Push { visible: page.asking; objectName: "endNow"; Layout.fillWidth: true; Layout.topMargin: 10; text: "End it now"; kind: "final"; onClicked: { const key = pane.it.key; page.asking = false; if (owner.endPermission(key)) { page.picked = ""; Tally.add("ended") } } }
            }
        }
    }
}
