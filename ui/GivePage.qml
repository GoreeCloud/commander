import QtQuick
import QtQuick.Dialogs
import QtQuick.Layouts
import QtQuick.Templates as T

// Giving one permission, in three steps. Nothing is allowed before the last one and the password.
ColumnLayout {
    id: page
    property bool narrow: false
    property int step: 0
    property string what: "change"
    property var place: null
    property string who: "phone"
    property int days: 7
    readonly property var can: owner.canGive(what)
    readonly property bool usable: can.good && place !== null && place.good && (what !== "change" || who === "nobody" || can.phones.length > 0)
    readonly property var kinds: [
        { name: "read", title: "Read files", text: "See names, read and search in one folder.", picture: "file" },
        { name: "change", title: "Change files", text: "Write, rename and move in one folder. Each change can be undone.", picture: "pen" },
        { name: "look", title: "Use programs in the sandbox", text: "Look around with programs such as git and grep. They can’t change your files or use a network.", picture: "box" },
        { name: "run", title: "Run any command", text: "Outside the sandbox. Your phone decides every time.", picture: "run" }]
    readonly property var kind: kinds.find(k => k.name === what)
    readonly property string client: owner.client === "Apps" ? "Your assistant" : owner.client
    readonly property string shownPlace: place && place.good ? Look.shown(place.place) : ""
    signal gone()
    spacing: 0
    onWhatChanged: who = can.phones.length || what !== "change" ? "phone" : "nobody"
    function to(next) { step = next; flick.contentY = 0 }
    FolderDialog { id: picker; title: "Choose the folder"; onAccepted: page.choose(selectedFolder) }
    function choose(folder) { place = owner.lookInto(folder) }

    Top {
        Layout.fillWidth: true; Layout.rightMargin: 12; Layout.bottomMargin: 22
        narrow: page.narrow || page.width < 820
        title: page.step === 0 ? "Give access" : page.step === 1 ? page.kind.title : "Is this right?"
        below: page.step === 0 ? "What should " + page.client + " be able to do?" : page.step === 1 ? ({ read: "Where may " + page.client + " read, and for how long?", change: "Where may " + page.client + " change files, and for how long?", look: "Where may " + page.client + " look around, and for how long?", run: "Where may " + page.client + " start commands, and for how long?" })[page.what] : "Nothing is allowed until you confirm it."
        Row {
            spacing: page.narrow ? 14 : 24
            Repeater {
                model: ["What", "Where and how long", "Check"]
                Row {
                    id: mark
                    required property string modelData
                    required property int index
                    spacing: 9
                    Rectangle {
                        width: 24; height: 24; radius: 12; anchors.verticalCenter: parent.verticalCenter
                        color: mark.index <= page.step ? Look.accent : "transparent"; border.width: mark.index <= page.step ? 0 : 2; border.color: Look.edge
                        Picture { visible: mark.index < page.step; anchors.centerIn: parent; name: "ok"; tint: Look.accentInk; size: 15 }
                        Words { visible: mark.index >= page.step; anchors.centerIn: parent; text: mark.index + 1; font.pixelSize: 13; font.weight: Font.Bold; color: mark.index === page.step ? Look.accentInk : Look.soft; Accessible.ignored: true }
                    }
                    Words { visible: !page.narrow || mark.index === page.step; text: mark.modelData; font.pixelSize: 15; font.weight: mark.index === page.step ? Font.DemiBold : Font.Normal; color: mark.index === page.step ? Look.ink : Look.soft; wrapMode: Text.NoWrap; anchors.verticalCenter: parent.verticalCenter; Accessible.name: mark.modelData + (mark.index < page.step ? ", done" : mark.index === page.step ? ", now" : "") }
                }
            }
        }
    }
    Flickable {
        id: flick
        Layout.fillWidth: true; Layout.fillHeight: true
        contentHeight: column.implicitHeight + 16; clip: true; boundsBehavior: Flickable.StopAtBounds
        T.ScrollBar.vertical: Scroll {}
        Column {
            id: column
            width: Math.min(760, flick.width - 14)
            Column {
                visible: page.step === 0; width: parent.width; spacing: 2
                Repeater {
                    model: page.kinds
                    T.RadioButton {
                        id: kind
                        required property var modelData
                        objectName: "give-" + modelData.name
                        width: column.width; implicitHeight: kindWords.implicitHeight + 34
                        checked: page.what === modelData.name
                        Accessible.name: modelData.title; Accessible.description: modelData.text
                        onClicked: page.what = modelData.name
                        background: Item {
                            Rectangle { anchors.fill: parent; radius: 20; color: kind.checked ? Look.chosen : Look.ink; opacity: kind.checked ? 1 : kind.hovered ? 0.05 : 0 }
                            Rectangle { anchors.fill: parent; radius: 20; color: "transparent"; border.width: 2; border.color: Look.ink; visible: kind.visualFocus }
                        }
                        indicator: Rectangle {
                            x: 18; anchors.verticalCenter: parent.verticalCenter; width: 22; height: 22; radius: 11; color: "transparent"; border.width: 2; border.color: kind.checked ? Look.accent : Look.edge
                            Rectangle { anchors.centerIn: parent; width: 12; height: 12; radius: 6; color: Look.accent; visible: kind.checked }
                        }
                        contentItem: Item {
                            Picture { x: 58; visible: !page.narrow; name: kind.modelData.picture; tint: Look.accent; size: 28; anchors.verticalCenter: parent.verticalCenter }
                            Column {
                                id: kindWords
                                x: page.narrow ? 56 : 104; width: parent.width - x - 16; anchors.verticalCenter: parent.verticalCenter
                                Words { width: parent.width; text: kind.modelData.title; font.pixelSize: 18; lineHeight: 25; font.weight: Font.DemiBold; Accessible.ignored: true }
                                Words { width: parent.width; text: kind.modelData.text; font.pixelSize: 15; lineHeight: 22; color: kind.checked ? Look.chosenSoft : Look.soft; Accessible.ignored: true }
                            }
                        }
                    }
                }
                Words { width: parent.width; leftPadding: 18; rightPadding: 18; topPadding: 18; color: page.can.good ? Look.soft : Look.warn; font.pixelSize: 15; lineHeight: 23; text: page.can.good ? "When " + page.client + " reads or changes files, passwords, keys and other secret files stay hidden. A command outside the sandbox can read whatever you can, so your phone decides every time." : page.can.why }
            }
            Column {
                visible: page.step === 1; width: parent.width
                Part { text: "Folder"; topPadding: 0; bottomPadding: 8 }
                Rectangle {
                    width: parent.width; height: 60; radius: 20; color: "transparent"; border.width: 2; border.color: page.place && !page.place.good ? Look.bad : Look.edge
                    Picture { x: 18; name: "folder"; tint: Look.accent; size: 24; anchors.verticalCenter: parent.verticalCenter }
                    Words { anchors { left: parent.left; leftMargin: 56; right: pick.left; rightMargin: 12; verticalCenter: parent.verticalCenter } text: page.shownPlace || "No folder yet"; color: page.shownPlace ? Look.ink : Look.soft; font.pixelSize: 17; font.weight: page.shownPlace ? Font.Medium : Font.Normal; wrapMode: Text.NoWrap; elide: Text.ElideMiddle }
                    Push { id: pick; objectName: "givePick"; kind: "soft"; text: "Choose"; implicitHeight: 44; anchors { right: parent.right; rightMargin: 8; verticalCenter: parent.verticalCenter } onClicked: picker.open() }
                }
                Words { visible: text !== ""; width: parent.width; topPadding: 8; font.pixelSize: 15; lineHeight: 22; color: page.place && !page.place.good ? Look.bad : Look.soft
                    text: page.what === "run" ? (page.place && !page.place.good ? page.place.text : "Commands start in this folder. They are not locked into it: what you approve can reach everything that your account can.") : page.place ? page.place.text : "" }
                Part { text: page.what === "change" ? "Who decides about each change" : "Who decides" }
                Column {
                    visible: page.what === "change"; width: parent.width
                    Choice { objectName: "give-phone"; text: "My phone, every time"; below: page.can.phones.length ? "You see the exact change before it happens." : "No phone may decide here yet."; enabled: page.can.phones.length > 0; checked: page.who === "phone"; onClicked: page.who = "phone" }
                    Choice { objectName: "give-nobody"; text: "Nobody. It happens at once"; below: "You can undo each change later."; last: true; checked: page.who === "nobody"; onClicked: page.who = "nobody" }
                }
                Words { visible: page.what !== "change"; width: parent.width; topPadding: 6; text: page.what === "run" ? "Your phone, every time. It shows the exact command and asks you twice." : "Nobody. It happens by itself, and changes nothing." }
                Part { text: "Ends by itself after"; bottomPadding: 8 }
                Flow {
                    width: parent.width; spacing: 8
                    Repeater {
                        model: [[1, "1 day"], [7, "7 days"], [30, "30 days"], [90, "90 days"]]
                        T.RadioButton {
                            id: span
                            required property var modelData
                            objectName: "give-days-" + modelData[0]
                            text: modelData[1]; implicitHeight: 48; implicitWidth: spanText.implicitWidth + 40
                            checked: page.days === modelData[0]; Accessible.name: text
                            onClicked: page.days = modelData[0]
                            indicator: null
                            background: Rectangle { radius: 18; color: span.checked ? Look.chosen : "transparent"; border.width: 2; border.color: span.checked ? Look.accent : Look.edge
                                Rectangle { anchors.fill: parent; anchors.margins: -4; radius: 22; color: "transparent"; border.width: 2; border.color: Look.ink; visible: span.visualFocus } }
                            contentItem: Item { Words { id: spanText; anchors.centerIn: parent; text: span.text; font.weight: span.checked ? Font.DemiBold : Font.Medium; wrapMode: Text.NoWrap; Accessible.ignored: true } }
                        }
                    }
                }
                Words { width: parent.width; topPadding: 8; font.pixelSize: 15; lineHeight: 22; color: Look.soft; text: "That is " + owner.endOf(page.days, true) + ". 90 days is the longest." }
            }
            Column {
                id: last
                visible: page.step === 2; width: parent.width
                readonly property string inside: page.place && page.place.good ? Look.shown(page.place.name) : ""
                Words { width: parent.width; bottomPadding: 14; font.pixelSize: page.narrow ? 21 : 26; lineHeight: page.narrow ? 31 : 38; font.weight: Font.Medium
                    text: page.client + " may " + ({ read: "read files in ", change: "change files in ", look: "use programs in the sandbox in ", run: "start any command in " })[page.what] + last.inside + (page.what === "run" || page.what === "change" && page.who === "phone" ? ", after your phone said yes" : "") + ", until " + owner.endOf(page.days, false) + "." }
                Repeater {
                    id: facts
                    // Mesh names the permissions that it lets through, except for reading.
                    readonly property var also: page.what === "read" ? [] : [["Also needed", "Mesh has a list of its own for this. It has to let this permission through before " + page.client + " can use it."]]
                    model: page.step !== 2 ? [] : [
                        ["Folder", page.shownPlace],
                        ["It can", ({ read: "see names, read and search files there", change: "read, write, rename and move files there", look: "read and search files there, and use these programs: " + owner.lookPrograms().join(", "), run: "do anything that your account can do on this computer" })[page.what]],
                        ["It can’t", ({ read: "change anything, or leave the folder", change: "remove files, or leave the folder", look: "change anything, use a network, or leave the folder", run: "start anything without your phone" })[page.what] + (page.what !== "run" && page.place.hidden ? ". The " + (page.place.hidden === 1 ? "hidden one stays" : page.place.hidden + " hidden ones stay") + (page.what === "look" ? " closed" : " hidden") : "")],
                        ["Undo", ({ read: "Nothing changes", change: "Each change can be undone", look: "Nothing in your folder changes", run: "Commander can’t undo a command" })[page.what]],
                        ["Who decides", page.what === "run" || page.what === "change" && page.who === "phone" ? page.can.phones.join(" or ") : "Nobody. It happens by itself"]].concat(also)
                    Line { required property var modelData; required property int index; objectName: "fact-" + modelData[0]; text: modelData[0]; below: modelData[1]; last: index === facts.count - 1 }
                }
                Row {
                    topPadding: 16; spacing: 12; width: parent.width
                    Picture { name: "lock"; tint: Look.accent; size: 24 }
                    Words { width: parent.width - 36; color: Look.soft; text: "Your computer asks for your password. Only you can give access." }
                }
            }
        }
    }
    Item {
        Layout.fillWidth: true; Layout.rightMargin: 12; Layout.topMargin: 12; Layout.bottomMargin: page.narrow ? 0 : 10
        implicitHeight: 48
        Push { objectName: "giveBack"; text: page.step ? "Back" : "Cancel"; enabled: !owner.busy; onClicked: page.step ? page.to(page.step - 1) : page.gone() }
        Push {
            objectName: "giveNext"; anchors.right: parent.right; kind: "main"; implicitWidth: Math.max(140, text.length * 9 + 50)
            text: page.step < 2 ? "Next" : owner.busy ? "Waiting for your password" : "Allow it"
            enabled: !owner.busy && (page.step === 0 ? page.can.good : page.usable)
            onClicked: page.step < 2 ? page.to(page.step + 1) : owner.give(page.what, page.place.url, page.who, page.days)
        }
    }
}
