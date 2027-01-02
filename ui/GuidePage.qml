import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T

// The setup guide: four steps in one continuous picture. It changes nothing that is allowed.
Item {
    id: page
    required property var app
    readonly property bool narrow: width < 860
    readonly property int step: Math.max(0, Math.min(3, Choices.guide.step))
    readonly property var steps: ["What it does", "What is ready", "What stays private", "You are in charge"]
    readonly property var found: step === 1 ? owner.setup() : ({ programs: true, phones: [], link: "up", merge: "ready" })
    readonly property bool ready: found.programs && found.phones.length > 0 && found.link === "up"
    property bool how: false
    readonly property var mesh: owner.permissions.filter(p => p.who === "mesh" && p.group !== "ended")
    readonly property int waits: mesh.filter(p => p.group === "phone").length
    signal finished(string to)
    function to(next) { how = false; Choices.guide.step = next; flick.contentY = 0; heading.forceActiveFocus() }
    function done(where) { finished(where) }
    Accessible.role: Accessible.Pane; Accessible.name: "Setup, step " + (step + 1) + " of 4"

    Rectangle {
        id: side
        x: page.narrow ? 8 : 12; y: x; width: page.narrow ? parent.width - 16 : Math.min(452, page.width * 0.36); height: page.narrow ? 190 : parent.height - 24
        radius: 26; color: Look.teal
        DragHandler { target: null; onActiveChanged: if (active) page.app.startSystemMove() }
        Row {
            x: page.narrow ? 16 : 34; y: page.narrow ? 12 : 26; spacing: 12
            Image { readonly property int s: page.narrow ? 32 : 44; source: "qrc:/commander/com.goreecloud.commander.svg"; sourceSize: Qt.size(s, s); width: s; height: s; Accessible.ignored: true }
            Words { text: "Commander"; color: Look.mist; font.pixelSize: page.narrow ? 17 : 20; font.weight: Font.DemiBold; anchors.verticalCenter: parent.verticalCenter; wrapMode: Text.NoWrap }
        }
        WindowDots { visible: page.narrow; onDark: true; target: page.app; anchors { right: parent.right; rightMargin: 4; top: parent.top; topMargin: 6 } }
        Item {
            id: picture
            readonly property real wide: page.narrow ? 230 : Math.min(384, side.width - 68)
            width: wide; height: wide * 0.32
            x: (parent.width - width) / 2; y: page.narrow ? 74 : (parent.height - height) / 2 - 40
            Way { visible: page.step === 0 || page.step === 3; anchors.centerIn: parent; unit: picture.wide / 200; state_: page.step === 3 ? "closed" : "open"; tone: Look.mist; inner: Look.deep; dotTone: "#3F7A84"; hopTone: Look.amber }
            Art { visible: page.step === 1 || page.step === 2; anchors.centerIn: parent; step: page.step === 1 ? 1 : 2; good: page.ready; wide: picture.wide }
        }
        Column {
            visible: !page.narrow
            x: 34; y: parent.height - height - 30; width: parent.width - 60
            Repeater {
                model: page.steps
                Row {
                    id: mark
                    required property string modelData
                    required property int index
                    readonly property bool past: index < page.step
                    readonly property bool on: index === page.step
                    height: 40; spacing: 14
                    Rectangle {
                        anchors.verticalCenter: parent.verticalCenter; width: 26; height: 26; radius: 13
                        color: mark.on ? Look.amber : mark.past ? "#1D616C" : "transparent"; border.width: mark.on || mark.past ? 0 : 2; border.color: "#6FA3AB"
                        Picture { visible: mark.past; anchors.centerIn: parent; name: "ok"; tint: Look.mist; size: 16 }
                        Words { visible: !mark.past; anchors.centerIn: parent; text: mark.index + 1; font.pixelSize: 14; font.weight: Font.Bold; color: mark.on ? "#0B2A30" : "#CFE6E6"; Accessible.ignored: true }
                    }
                    Words { anchors.verticalCenter: parent.verticalCenter; text: mark.modelData; color: mark.on || mark.past ? Look.mist : "#CFE6E6"; font.weight: mark.on ? Font.DemiBold : Font.Normal; wrapMode: Text.NoWrap; Accessible.name: mark.modelData + (mark.past ? ", done" : mark.on ? ", now" : "") }
                }
            }
        }
        Row {
            visible: page.narrow
            x: 20; y: parent.height - 22; width: parent.width - 40; spacing: 8
            Repeater { model: 4; Rectangle { required property int index; width: (side.width - 64) / 4; height: 6; radius: 3; color: index <= page.step ? Look.amber : "#3F7A84" } }
        }
    }
    Item {
        id: main
        x: page.narrow ? 20 : side.x + side.width + Math.max(32, Math.min(64, page.width * 0.05)); width: page.width - x - (page.narrow ? 20 : 12)
        y: page.narrow ? side.y + side.height + 12 : 12; height: page.height - y - (page.narrow ? 20 : 28)
        Item {
            visible: !page.narrow; width: parent.width; height: 44
            DragHandler { target: null; onActiveChanged: if (active) page.app.startSystemMove() }
            WindowDots { target: page.app; anchors.right: parent.right }
        }
        Flickable {
            id: flick
            y: page.narrow ? 0 : 52; width: parent.width; height: buttons.y - y - 12
            contentHeight: column.y + column.height + 8; clip: true; boundsBehavior: Flickable.StopAtBounds
            T.ScrollBar.vertical: Scroll {}
            Column {
                id: column
                width: Math.min(620, flick.width - 14)
                y: page.narrow ? 8 : Math.max(0, (flick.height - height) / 2 - 20)
                Words { id: heading; objectName: "guideHeading"; focus: true; width: parent.width; font.pixelSize: page.narrow ? 30 : 40; lineHeight: page.narrow ? 38 : 48; font.weight: Font.Bold; font.letterSpacing: -0.8; Accessible.role: Accessible.Heading
                    text: ["Decide who uses this computer", page.ready ? "This computer is ready" : "Something is still missing", "What stays private", "You are in charge"][page.step] }
                Words { width: parent.width; topPadding: page.narrow ? 8 : 14; bottomPadding: page.step === 2 ? 0 : page.narrow ? 8 : 18; color: Look.soft; font.pixelSize: page.narrow ? 16 : 18; lineHeight: page.narrow ? 24 : 28
                    text: ["An assistant like Claude can read files, try things and run commands here. Commander lets it do only what you allow, and keeps a receipt of everything.",
                        page.ready ? "Commander looked at what is already here. Nothing was changed." : "Commander looked at what is here. You can go on, and what is missing can follow later.",
                        "Two choices. You can change both later in Settings.",
                        owner.stopped ? "Everything is stopped right now. Nobody may use this computer." : page.mesh.length ? owner.client + " may already use this computer: " + page.mesh.length + (page.mesh.length === 1 ? " permission" : " permissions") + (page.waits ? ", and " + page.waits + " of them " + (page.waits === 1 ? "waits" : "wait") + " for your phone every time." : ".") : "Nobody may use this computer yet. You decide when that changes."][page.step] }
                Column {
                    visible: page.step === 0; width: parent.width
                    Line { text: "You allow it, piece by piece"; below: "Each permission has a place, a limit and an end date."; picture: "access" }
                    Line { text: "Your phone decides about the rest"; below: "One exact command or change at a time."; picture: "phone" }
                    Line { text: "You can stop it at any time"; below: "One permission, one command, or everything at once."; picture: "hand"; last: true }
                }
                Column {
                    visible: page.step === 1; width: parent.width
                    Line { stack: page.narrow; text: "Commander’s programs"; below: "They belong to your account and run only when asked."; picture: "box"; Finding { good: page.found.programs; text: page.found.programs ? "Ready" : "Missing" } }
                    Line { stack: page.narrow; text: "Your phones"; below: page.found.phones.length ? page.found.phones.join(" and ") + " may decide." : "None may decide yet. Pair one in Mobile Commander."; picture: "phone"; Finding { good: page.found.phones.length > 0; text: page.found.phones.length === 1 ? "1 phone" : page.found.phones.length ? page.found.phones.length + " phones" : "None yet" } }
                    Line { stack: page.narrow; text: "The link to Mesh"; below: "This computer connects out. Nobody connects in through it."; picture: "link"; Finding { good: page.found.link === "up"; text: page.found.link === "up" ? "Connected" : page.found.link === "down" ? "Stopped" : "Not set up" } }
                    Line {
                        visible: page.found.merge !== "none"; stack: page.narrow; text: "Merging on GitHub"; picture: "key"; last: true
                        below: page.how ? "1. On GitHub, make a key for this one project. It may write the contents, and read the pull requests and checks.\n2. " + (page.found.mergeTool ? "Type gc-merge-key in a terminal and paste the key there. It stays hidden." : "Save it in the file that merge-policy.json names, readable only by you.") + "\n3. Every merge still waits for your phone." : "Optional. You make a key on GitHub and save it here."
                        Push { objectName: "howMerge"; visible: page.found.merge === "missing" && !page.how; text: "Show how"; implicitHeight: 44; onClicked: page.how = true }
                        Finding { visible: page.found.merge === "ready"; text: "Ready" }
                    }
                }
                Column {
                    visible: page.step === 2; width: parent.width
                    Part { text: "Screenshots" }
                    Shots { width: parent.width }
                    Part { text: "Analytics on this computer" }
                    Line { text: "Count how you use Commander"; below: "Only numbers, such as how often you stopped a command. They stay on this computer, and nothing is sent."; last: true
                        Toggle { objectName: "guideCount"; Accessible.name: "Count how you use Commander"; checked: Tally.on; onToggled: Tally.turn(checked) } }
                }
                Column {
                    visible: page.step === 3; width: parent.width
                    Line { text: "Stop everything"; below: "The amber button on the Access page. It works at once, for everyone."; picture: "hand" }
                    Line { text: "Every answer is kept"; below: "Receipts show what was asked for and what came of it."; picture: "receipts" }
                    Line { text: "Help is in Settings, under Support"; below: "You can open this guide and the tips again there."; picture: "settings"; last: true }
                }
            }
        }
        Item {
            id: buttons
            width: parent.width - (page.narrow ? 0 : 40); height: 48; y: parent.height - height
            T.Button {
                id: skip
                objectName: "guideSkip"
                visible: page.step === 0
                text: "Skip the guide"; width: skipText.implicitWidth + 16; height: 48
                Accessible.name: text
                onClicked: page.done("access")
                contentItem: Item { Words { id: skipText; anchors.centerIn: parent; text: skip.text; color: Look.accent; font.weight: Font.DemiBold; wrapMode: Text.NoWrap; Accessible.ignored: true } }
                background: Rectangle { radius: 16; color: "transparent"; border.width: skip.visualFocus ? 2 : 0; border.color: Look.ink }
            }
            Push { objectName: "guideBack"; visible: page.step > 0; text: "Back"; onClicked: page.to(page.step - 1) }
            Row {
                anchors.right: parent.right; spacing: 12
                Push { objectName: "guideGive"; visible: page.step === 3 && !owner.stopped && !page.narrow; text: "Give access"; onClicked: page.done("give") }
                Push { objectName: "guideNext"; implicitWidth: Math.max(140, text.length * 9 + 50); kind: "main"; text: page.step === 0 ? "Start" : page.step === 3 ? "Open Commander" : "Next"; onClicked: page.step === 3 ? page.done("access") : page.to(page.step + 1) }
            }
        }
    }
}
