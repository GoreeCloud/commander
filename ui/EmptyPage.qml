import QtQuick
import QtQuick.Templates as T

Flickable {
    id: page
    property bool narrow: false
    signal give()
    signal guide()
    contentHeight: Math.max(height, column.implicitHeight + 40); clip: true; boundsBehavior: Flickable.StopAtBounds
    T.ScrollBar.vertical: Scroll {}
    Column {
        id: column
        x: page.narrow ? 0 : 28
        y: Math.max(20, (page.contentHeight - height) / 2 - (page.narrow ? 0 : 35))
        width: Math.min(600, page.width - x - 20)
        Image {
            width: page.narrow ? 220 : 300; height: width / 2; sourceSize: Qt.size(width, height)
            Accessible.ignored: true
            source: "data:image/svg+xml;utf8," + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 300 150"><rect x="116" y="6" width="176" height="108" rx="20" fill="A"/><rect x="130" y="20" width="148" height="80" rx="9" fill="B"/><rect x="192" y="114" width="24" height="18" fill="A"/><rect x="160" y="130" width="88" height="14" rx="7" fill="A"/><path d="M8 60h20M44 60h20M80 60h20" stroke="D" stroke-width="7" stroke-linecap="round"/><circle cx="204" cy="54" r="10" fill="#FFC04D"/><path d="M204 58v22" stroke="#FFC04D" stroke-width="8" stroke-linecap="round"/></svg>'.replace(/"A"/g, '"' + Look.accent + '"').replace(/"B"/g, '"' + Look.page + '"').replace(/"D"/g, '"' + Look.dots + '"'))
        }
        Words { width: parent.width; topPadding: page.narrow ? 24 : 34; text: "Nobody may use this computer"; font.pixelSize: page.narrow ? 32 : 44; lineHeight: page.narrow ? 40 : 52; font.weight: Font.Bold; font.letterSpacing: -1; Accessible.role: Accessible.Heading }
        Words { width: parent.width; topPadding: 14; text: "That is how Commander starts. When you allow something, it appears here with its end date, and you can end it at any time."; font.pixelSize: 18; lineHeight: 28; color: Look.soft }
        Flow {
            width: parent.width; spacing: 12; topPadding: 30
            Push { objectName: "emptyGuide"; text: "Show me how it works"; kind: "main"; onClicked: page.guide() }
            Push { text: "Give access"; onClicked: page.give() }
        }
    }
}
