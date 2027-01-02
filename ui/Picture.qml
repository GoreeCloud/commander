import QtQuick

// A small drawing in the color that is asked for.
Image {
    id: picture
    property string name
    property color tint: Look.ink
    property int size: 22
    readonly property var shapes: ({
        access: '<circle cx="8" cy="15" r="4"/><path d="M11 12l8-8M16 7l3 3"/>',
        run: '<path d="M5 6l6 6-6 6M13 18h6"/>',
        receipts: '<path d="M6 3h12v18l-3-2-3 2-3-2-3 2zM9.500 8h5M9.500 12h5"/>',
        settings: '<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/>',
        computer: '<rect x="5" y="5" width="14" height="10" rx="2"/><path d="M3 19h18"/>',
        ok: '<path d="M5 12.500l4.500 4.500L19 7.500"/>', no: '<path d="M7 7l10 10M17 7L7 17"/>',
        hand: '<circle cx="12" cy="12" r="8.500"/><path d="M6.500 6.500l11 11"/>',
        find: '<circle cx="11" cy="11" r="6"/><path d="M16 16l4 4"/>',
        next: '<path d="M9 5l7 7-7 7"/>', back: '<path d="M15 5l-7 7 7 7"/>',
        phone: '<rect x="7" y="3" width="10" height="18" rx="2.500"/><path d="M11 18h2"/>',
        box: '<path d="M4 8l8-4 8 4v8l-8 4-8-4zM4 8l8 4 8-4M12 12v8"/>',
        link: '<path d="M10 14a4 4 0 0 0 6 .5l3-3a4 4 0 0 0-5.700-5.700L12 7M14 10a4 4 0 0 0-6-.5l-3 3a4 4 0 0 0 5.700 5.700L12 17"/>',
        key: '<circle cx="8" cy="15" r="4"/><path d="M11 12l8-8M16 7l3 3"/>', lock: '<rect x="5" y="11" width="14" height="9" rx="2"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/>',
        file: '<path d="M6 3h8l4 4v14H6zM14 3v4h4"/>', pen: '<path d="M4 20l1-4L16 5l3 3L8 19zM14 7l3 3"/>',
        folder: '<path d="M3 7.500a2 2 0 0 1 2-2h4l2 2.500h8a2 2 0 0 1 2 2V17a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>',
        stop: '<rect x="6" y="6" width="12" height="12" rx="2.500" fill="TINT"/>'
    })
    sourceSize: Qt.size(size, size)
    width: size; height: size
    source: name ? "data:image/svg+xml;utf8," + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="TINT" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">'.replace("TINT", tint) + (shapes[name] || "").replace("TINT", tint) + '</svg>') : ""
    Accessible.ignored: true
}
