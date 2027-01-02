import QtQuick
import QtQuick.Layouts

GridLayout {
    columns: width > 520 ? 2 : 1; columnSpacing: 36; rowSpacing: 20
    Image {
        Layout.topMargin: 36; Layout.preferredWidth: 150; Layout.preferredHeight: 150; sourceSize: Qt.size(150, 150); Accessible.ignored: true
        source: "data:image/svg+xml;utf8," + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 150 150"><path d="M56 14h38M64 14v44L28 118a12 12 0 0 0 10 18h74a12 12 0 0 0 10-18L86 58V14" fill="none" stroke="A" stroke-width="10" stroke-linecap="round" stroke-linejoin="round"/><path d="M46 100h58l12 20a6 6 0 0 1-5 8H39a6 6 0 0 1-5-8z" fill="D"/><circle cx="68" cy="112" r="6" fill="#FFC04D"/><circle cx="86" cy="90" r="5" fill="#FFC04D"/></svg>'.replace('"A"', '"' + Look.accent + '"').replace('"D"', '"' + Look.dots + '"'))
    }
    Column {
        Layout.fillWidth: true; Layout.topMargin: 20; spacing: 8
        Words { width: parent.width; text: "Nothing to try right now"; font.pixelSize: 22; lineHeight: 30; font.weight: Font.DemiBold }
        Words { width: parent.width; color: Look.soft; text: "New ideas appear here first. Each one is off until you turn it on, says what may go wrong, and can be turned off again without losing anything." }
    }
}
