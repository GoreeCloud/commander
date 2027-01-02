import QtQuick

Column {
    id: page
    // Only a new address replaces what is being typed.
    readonly property string saved: ai.address
    onSavedChanged: address.text = saved
    Component.onCompleted: address.text = saved
    Words { width: parent.width; topPadding: 8; color: Look.soft; text: "Commander has no AI feature of its own yet. What you save here is used only when one exists and you turn it on. " + (owner.client === "Apps" ? "An assistant" : owner.client) + " reaches this computer without it." }
    Part { text: "Which one is used" }
    Choice { objectName: "ai-none"; text: "None"; below: "AI is off."; checked: ai.use === "none"; onClicked: ai.choose("none") }
    Choice { objectName: "ai-server"; text: "My GoreeCloud AI server"; below: ai.serverSaved ? "Questions go to your own server, " + Look.shown(ai.address) + "." : "Questions go to your own server. Save it below first."; enabled: ai.serverSaved; checked: ai.use === "server"; onClicked: ai.choose("server") }
    Choice { objectName: "ai-router"; text: "OpenRouter"; below: "Questions go to OpenRouter and can cost money." + (ai.routerSaved ? "" : " Save a key below first."); enabled: ai.routerSaved; checked: ai.use === "router"; last: true; onClicked: ai.choose("router") }
    Words { visible: ai.notice !== ""; width: parent.width; topPadding: 10; text: ai.notice; color: ai.good ? Look.good : Look.warn; font.weight: Font.Medium; Accessible.role: Accessible.AlertMessage }
    Part { text: "My GoreeCloud AI server" }
    Flow {
        width: parent.width; spacing: 12; topPadding: 8
        readonly property bool two: width > 560
        Field { id: address; objectName: "aiAddress"; width: parent.two ? parent.width * 0.58 : parent.width; label: "Server address"; hint: "https://"; input.objectName: "aiAddressInput" }
        Field { id: token; width: parent.two ? parent.width * 0.42 - 12 : parent.width; label: "Access token"; secret: true; hint: ai.serverSaved ? "Saved" : "Not saved yet"; input.objectName: "aiTokenInput" }
        Push { objectName: "aiServerSave"; text: token.text || !ai.serverSaved ? "Test and save" : "Test again"; enabled: !ai.busy; onClicked: { ai.testAndSave("server", address.text, token.text); token.text = "" } }
        Push { objectName: "aiServerRemove"; visible: ai.serverSaved; text: "Remove"; kind: "bad"; enabled: !ai.busy; onClicked: ai.remove("server") }
    }
    Part { text: "OpenRouter" }
    Flow {
        width: parent.width; spacing: 12; topPadding: 8
        Field { id: key; width: parent.width > 560 ? parent.width * 0.58 : parent.width; label: "OpenRouter API key"; secret: true; hint: ai.routerSaved ? "Saved" : "Not saved yet"; input.objectName: "aiKeyInput" }
        Item { width: parent.width > 560 ? parent.width * 0.3 : 0; height: 1 }
        Push { objectName: "aiRouterSave"; text: key.text || !ai.routerSaved ? "Test and save" : "Test again"; enabled: !ai.busy; onClicked: { ai.testAndSave("router", "", key.text); key.text = "" } }
        Push { visible: ai.routerSaved; text: "Remove"; kind: "bad"; enabled: !ai.busy; onClicked: ai.remove("router") }
    }
    Words { width: parent.width; topPadding: 14; font.pixelSize: 15; lineHeight: 22; color: Look.soft; text: "The token and the key are kept in your computer’s password store and hidden after saving. A test sends one of them to its own address, and nothing else." }
}
