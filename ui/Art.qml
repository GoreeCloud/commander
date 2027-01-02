import QtQuick

// The pictures of the setup guide, drawn with the app's own shapes.
Image {
    id: art
    property int step: 1
    property real wide: 384
    property bool good: true
    width: wide; height: wide * 64 / 200; sourceSize: Qt.size(width, height)
    Accessible.ignored: true
    readonly property string screen: '<rect x="148" y="6" width="50" height="38" rx="8" fill="#F4FBFA"/><rect x="154" y="12" width="38" height="26" rx="3" fill="#0B3840"/><rect x="169" y="44" width="8" height="8" fill="#F4FBFA"/><rect x="159" y="51" width="28" height="6" rx="3" fill="#F4FBFA"/><path d="M64 26h72" stroke="#3F7A84" stroke-width="4" stroke-linecap="round" stroke-dasharray="1 10"/>'
    readonly property string mark: 'fill="none" stroke="#FFC04D" stroke-linecap="round" stroke-linejoin="round"'
    source: "data:image/svg+xml;utf8," + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 64">' + screen + (step === 1
        ? (good ? '<path d="M164 25l6 6 12-13" stroke-width="5" ' + mark + '/>' : '') + '<rect x="18" y="4" width="28" height="48" rx="7" fill="#F4FBFA"/><rect x="22" y="10" width="20" height="32" rx="2" fill="#0B3840"/>' + (good ? '<path d="M26 26l5 5 8-9" stroke-width="4" ' + mark + '/>' : '')
        : '<path d="M163 25h20" stroke-width="5" stroke-dasharray="1 9" ' + mark + '/><path d="M2 26c10-16 38-16 48 0-10 16-38 16-48 0z" fill="#F4FBFA"/><circle cx="26" cy="26" r="7" fill="#0B3840"/><path d="M8 44L44 8" stroke-width="5" ' + mark + '/>') + '</svg>')
}
