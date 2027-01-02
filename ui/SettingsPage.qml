import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T

ColumnLayout {
    id: page
    property bool narrow: false
    property string section: ""
    readonly property bool single: width < 760
    readonly property string open: section || (single ? "" : "shots")
    signal guide()
    signal tips()
    signal receipts()
    readonly property var sections: [["shots", "Screenshots"], ["look", "Look"], ["notes", "Notifications"], ["keys", "Keyboard"], ["ai", "AI"], ["privacy", "Privacy"], ["labs", "GoreeCloud Labs"], ["support", "Support"], ["about", "About"]]
    // What can be found, with other words for it.
    readonly property var things: [
        ["shots", "Cover private details", "screenshot picture recording hide"], ["look", "Light or dark", "theme color appearance night"], ["look", "Keep everything still", "motion animation movement effects"],
        ["notes", "Messages on this computer", "notification alert"], ["notes", "GoreeCloud Notify", "phone devices alert"],
        ["keys", "Shortcuts", "hotkey keys keyboard"], ["ai", "My GoreeCloud AI server", "token address model"], ["ai", "OpenRouter", "api key model"],
        ["privacy", "Count how you use Commander", "analytics statistics numbers telemetry"], ["privacy", "Clear the numbers", "analytics delete"], ["labs", "Experiments", "beta try new"],
        ["support", "Questions and answers", "help faq troubleshooting"], ["support", "Show the setup guide again", "wizard onboarding"], ["support", "Show the tips again", "hints onboarding"],
        ["support", "Report a problem or an idea", "bug feedback feature"], ["support", "Report a security problem", "vulnerability"],
        ["about", "Version", "build revision channel"], ["about", "What is new", "changelog changes"], ["about", "Known issues", "bugs limits"], ["about", "Licenses", "apache qt fonts open source acknowledgments"], ["about", "Source code", "github repository"]]
    readonly property string wanted: search.text.trim().toLowerCase()
    readonly property var hits: !wanted ? [] : sections.filter(s => s[1].toLowerCase().includes(wanted)).map(s => [s[0], s[1], ""]).concat(things.filter(t => (t[1] + " " + t[2]).toLowerCase().includes(wanted)).map(t => [t[0], t[1], sections.find(s => s[0] === t[0])[1]])).slice(0, 9)
    function seek() { section = single ? "" : section; search.input.forceActiveFocus() }
    spacing: 0
    Top { Layout.fillWidth: true; Layout.rightMargin: 12; Layout.bottomMargin: page.narrow ? 16 : 22; narrow: page.narrow; title: "Settings"; below: "For Commander on this computer." }
    RowLayout {
        Layout.fillWidth: true; Layout.fillHeight: true
        spacing: 40
        Flickable {
            visible: !page.single || page.open === ""
            Layout.preferredWidth: page.single ? -1 : 208; Layout.fillWidth: page.single; Layout.fillHeight: true
            contentHeight: names.implicitHeight; clip: true; boundsBehavior: Flickable.StopAtBounds
            T.ScrollBar.vertical: Scroll {}
            Column {
                id: names
                width: parent.width - (page.single ? 12 : 4); spacing: 2
                Field { id: search; objectName: "settingsSearch"; x: 2; width: parent.width - 4; hint: "Search"; picture: "find"; bottomPadding: 10; most: 60; input.objectName: "settingsSearchInput"; onAccepted: if (page.hits.length) { page.section = page.hits[0][0]; text = "" } }
                Repeater {
                    model: page.wanted ? page.hits : page.sections
                    T.Button {
                        id: name
                        required property var modelData
                        readonly property bool on: !page.wanted && page.open === modelData[0]
                        objectName: page.wanted ? "hit-" + modelData[0] : "set-" + modelData[0]
                        x: 2; width: names.width - 4; implicitHeight: page.wanted ? label.implicitHeight + 16 : 44
                        text: modelData[1]; Accessible.name: modelData[2] ? text + ", in " + modelData[2] : text; Accessible.checked: on
                        onClicked: { page.section = modelData[0]; search.text = "" }
                        background: Rectangle { radius: 16; color: name.on ? Look.chosen : name.hovered ? Look.line : "transparent"; border.width: name.visualFocus ? 2 : 0; border.color: Look.ink }
                        contentItem: Item {
                            Column {
                                id: label
                                x: 16; width: parent.width - 30; anchors.verticalCenter: parent.verticalCenter
                                Words { width: parent.width; text: name.text; font.pixelSize: 15; lineHeight: 21; font.weight: name.on ? Font.DemiBold : Font.Medium; Accessible.ignored: true }
                                Words { visible: page.wanted !== "" && text !== ""; text: name.modelData[2] ?? ""; font.pixelSize: 13; lineHeight: 18; color: Look.soft; Accessible.ignored: true }
                            }
                            Picture { visible: page.single; name: "next"; tint: Look.edge; size: 18; anchors { right: parent.right; rightMargin: 8; verticalCenter: parent.verticalCenter } }
                        }
                    }
                }
                Words { visible: page.wanted !== "" && page.hits.length === 0; width: parent.width; leftPadding: 16; text: "Nothing fits that."; color: Look.soft; font.pixelSize: 15 }
            }
        }
        Flickable {
            id: body
            visible: page.open !== ""
            Layout.fillWidth: true; Layout.fillHeight: true
            contentHeight: inside.implicitHeight + 24; clip: true; boundsBehavior: Flickable.StopAtBounds
            T.ScrollBar.vertical: Scroll {}
            Column {
                id: inside
                // Room for the frame around a control that has the focus.
                x: page.single ? 4 : 12; width: Math.min(680, body.width - (page.single ? 22 : 36))
                Push { visible: page.single; objectName: "setBack"; text: "Settings"; picture: "back"; onClicked: page.section = "" }
                Item { visible: page.single; width: 1; height: 14 }
                Words { width: parent.width; text: page.sections.find(s => s[0] === page.open)?.[1] ?? ""; font.pixelSize: 22; lineHeight: 28; font.weight: Font.DemiBold; topPadding: 6; Accessible.role: Accessible.Heading }
                Loader {
                    id: loader
                    width: parent.width
                    source: page.open ? ({ shots: "SetShots.qml", look: "SetLook.qml", notes: "SetNotes.qml", keys: "SetKeys.qml", ai: "SetAi.qml", privacy: "SetPrivacy.qml", labs: "SetLabs.qml", support: "SetSupport.qml", about: "SetAbout.qml" })[page.open] : ""
                    onLoaded: body.contentY = 0
                }
                Connections { target: loader.item; ignoreUnknownSignals: true; function onGuide() { page.guide() } function onTips() { page.tips() } function onReceipts() { page.receipts() } }
            }
        }
    }
}
