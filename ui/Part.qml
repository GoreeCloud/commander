import QtQuick

// The small heading above a group of settings.
Words { width: parent ? parent.width : implicitWidth; topPadding: 20; bottomPadding: 2; font.pixelSize: 14; lineHeight: 20; font.weight: Font.DemiBold; color: Look.accent; Accessible.role: Accessible.Heading }
