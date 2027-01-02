import QtQuick

// Text from files and programs is never read as markup.
Text {
    color: Look.ink
    font.family: Look.family
    font.pixelSize: 16
    lineHeightMode: Text.FixedHeight
    lineHeight: Math.round(font.pixelSize * 1.45)
    textFormat: Text.PlainText
    wrapMode: Text.Wrap
    Accessible.name: text === "••••••••••" ? "covered" : text
}
