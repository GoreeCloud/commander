import QtQuick

Column {
    id: page
    property string view: ""
    readonly property var pages: ({
        news: ["What is new", [["Setup guide and tips", "Four steps at the first start, and tips that point at the real buttons. Both can be shown again under Support."], ["Giving access", "You can allow something in the app, always with an end date and always with your password."], ["More settings", "Look, notifications, keyboard, AI, privacy, Labs, support and this page."], ["Real screens", "Access, running commands and receipts, with a button that stops everything."]]],
        issues: ["Known issues", [["Only on Linux", "There is no version for other systems yet."], ["Only this computer", "The other computers in the list come later."], ["Not in the app yet", "Turning file changes down or approving them, and programs that build something. Your phone and the command line do that."], ["Two lists", "Changing files, using programs and running commands also need a place on the list of Mesh. Commander can’t see or change that list."], ["Messages", "They appear only while Commander is open."], ["Frosted glass", "GoreeCloud UI does not offer it for this kind of app yet."]]],
        licenses: ["Licenses", [["Commander", "Apache License 2.0. The artwork and the name are not part of it."], ["Qt " + about.qt, "GNU Lesser General Public License 3. It is used as it is, and not included in Commander."], ["Roboto and Roboto Mono", "Apache License 2.0. Commander uses them if they are installed."], ["Device core", "Its own libraries are listed in the source code, each with its license."]]]
    })
    Column {
        visible: page.view === ""; width: parent.width
        Row {
            topPadding: 18; bottomPadding: 10; spacing: 24
            Image { source: "qrc:/commander/com.goreecloud.commander.svg"; sourceSize: Qt.size(104, 104); width: 104; height: 104; Accessible.ignored: true }
            Column {
                anchors.verticalCenter: parent.verticalCenter; spacing: 4
                Words { text: "Commander"; font.pixelSize: 30; lineHeight: 38; font.weight: Font.Bold; font.letterSpacing: -0.4; wrapMode: Text.NoWrap }
                Words { width: Math.min(implicitWidth, page.width - 128); text: "Version " + about.version + ", development preview\n" + about.date + ", revision " + about.revision; color: Look.soft; lineHeight: 24 }
            }
        }
        Line { objectName: "about-news"; opens: true; text: "What is new"; onClicked: page.view = "news" }
        Line { opens: true; text: "Known issues"; onClicked: page.view = "issues" }
        Line { text: "Updates"; below: "This is a preview. It is updated by hand." }
        Line { opens: true; text: "Licenses"; below: "Commander is open source under Apache 2.0. Qt and the fonts have their own."; onClicked: page.view = "licenses" }
        Line { opens: true; text: "Source code"; below: "github.com/GoreeCloud/commander"; last: true; onClicked: Qt.openUrlExternally("https://github.com/GoreeCloud/commander") }
    }
    Column {
        visible: page.view !== ""; width: parent.width; topPadding: 12
        Push { objectName: "aboutBack"; text: "About"; picture: "back"; onClicked: page.view = "" }
        Part { text: page.view ? page.pages[page.view][0] : "" }
        Repeater {
            model: page.view ? page.pages[page.view][1] : []
            Line { required property var modelData; required property int index; text: modelData[0]; below: modelData[1]; last: index === page.pages[page.view][1].length - 1 }
        }
    }
}
