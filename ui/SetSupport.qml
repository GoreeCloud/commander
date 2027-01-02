import QtQuick
import QtQuick.Dialogs

Column {
    id: page
    property string view: ""
    property string kind: "problem"
    property bool versions: true
    signal guide()
    signal tips()
    readonly property string report: owner.withoutPrivate((kind === "problem" ? "A problem in Commander" : "An idea for Commander") + "\n\nIn short: " + (short.text.trim() || "…") + "\n\n" + (kind === "problem" ? "What happened, and how to make it happen again:\n" : "What it should do, and why:\n") + (long.text.trim() || "…") + (versions ? "\n\nCommander " + about.version + ", " + about.revision + "\n" + about.system : "") + "\n")
    FolderDialog { id: folder; title: "Save the report"; onAccepted: if (owner.saveReport(selectedFolder, page.report)) page.view = "" }
    Column {
        visible: page.view === ""; width: parent.width
        Part { text: "Find out more"; topPadding: 12 }
        Line { objectName: "help"; opens: true; text: "Questions and answers"; below: "How access, approvals and receipts work."; picture: "receipts"; onClicked: page.view = "help" }
        Line { objectName: "guideAgain"; opens: true; text: "Show the setup guide again"; below: "Nothing that you allowed changes."; picture: "settings"; onClicked: page.guide() }
        Line { objectName: "tipsAgain"; opens: true; text: "Show the tips again"; below: "They start on the Access page."; picture: "find"; last: true; onClicked: page.tips() }
        Part { text: "Tell us" }
        Line { stack: page.width < 480; text: "Report a problem or an idea"; below: "GoreeCloud Support is not open yet. Commander writes the report with you and saves it as a file."
            Push { objectName: "write"; text: "Write a report"; implicitHeight: 44; onClicked: page.view = "write" } }
        Line { stack: page.width < 480; text: "Report a security problem"; below: "It stays private. Until GoreeCloud Support is open, this needs a GitHub account."; last: true
            Push { text: "Open the private form"; implicitHeight: 44; onClicked: Qt.openUrlExternally("https://github.com/GoreeCloud/support/security/advisories/new") } }
    }
    Column {
        visible: page.view !== ""; width: parent.width; topPadding: 12
        Push { objectName: "supportBack"; text: "Support"; picture: "back"; onClicked: page.view = "" }
    }
    Column {
        visible: page.view === "help"; width: parent.width
        Part { text: "Questions and answers" }
        Repeater {
            model: page.view !== "help" ? [] : [
                ["Who can use this computer through Commander?", "Only who is on the Access page, only for what it says there, and only until the date beside it. Nobody is on it until you allow it."],
                ["What happens when something waits for my phone?", "Nothing runs or changes until you approve it. The phone shows the exact command or change. Without an answer, a request for a command ends after an hour."],
                ["How do I stop it?", "“Stop it” ends one command. “End this permission” ends one permission. “Stop everything” ends all of it at once. Turning it on again asks for your password."],
                ["Can Claude reach my passwords?", "When it reads or changes files, files that look like secrets stay hidden. A command that you approve outside the sandbox can read whatever your account can. Look at it closely before you say yes."],
                ["Why can’t Claude use something that I allowed?", "Mesh has a list of its own for changing files, using programs and running commands. A new permission has to be on both lists. Its name for Mesh is beside it on the Access page. Reading works right away."],
                ["What if the link has stopped?", "Nobody can ask for anything then. “Start it again” is on the Access page. If that does not help, restart the computer."],
                ["What if the receipts can’t be trusted?", "Somebody or something changed a log. Save a copy, stop everything, and find out what happened before you turn it on again."],
                ["A list is damaged. What now?", "Nothing in a damaged list is allowed. Beside each list is its last version from before Commander changed it. Its name ends with “.before-app”."]]
            Line { required property var modelData; required property int index; text: modelData[0]; below: modelData[1]; last: index === 7 }
        }
    }
    Column {
        visible: page.view === "write"; width: parent.width; spacing: 12
        Column {
            width: parent.width
            Part { text: "What is it?"; topPadding: 16 }
            Choice { text: "A problem"; checked: page.kind === "problem"; onClicked: page.kind = "problem" }
            Choice { objectName: "idea"; text: "An idea"; checked: page.kind === "idea"; last: true; onClicked: page.kind = "idea" }
        }
        Field { id: short; width: parent.width; label: "In short"; most: 160; input.objectName: "reportShort" }
        Paper { id: long; width: parent.width; label: page.kind === "problem" ? "What happened, and how to make it happen again" : "What it should do, and why"; area.objectName: "reportLong" }
        Line { text: "Add the versions"; below: "Of Commander, Qt and this system."; last: true; Toggle { Accessible.name: "Add the versions"; checked: page.versions; onToggled: page.versions = checked } }
        Column {
            width: parent.width; spacing: 6
            Words { text: "This is the whole report"; font.pixelSize: 14; lineHeight: 20; color: Look.soft }
            Rectangle { width: parent.width; height: whole.implicitHeight + 32; radius: 18; color: Look.block; Words { id: whole; objectName: "reportWhole"; x: 18; y: 16; width: parent.width - 36; text: page.report; font.pixelSize: 15; lineHeight: 23 } }
            Words { width: parent.width; font.pixelSize: 15; lineHeight: 22; color: Look.soft; text: "Your account name, email addresses, network addresses and what looks like a key are taken out. Look it over anyway: folder names and commands are only in it if you wrote them." }
        }
        Push { objectName: "saveReport"; text: "Save the report"; kind: "main"; enabled: short.text.trim() !== "" && long.text.trim() !== ""; onClicked: folder.open() }
    }
}
