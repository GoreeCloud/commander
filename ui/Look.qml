pragma Singleton
import QtQuick
import QtCore

// Colors, type and the two choices that every page follows: less movement, and covered details.
QtObject {
    id: look
    readonly property string mode: ["light", "dark"].includes(kept.mode) ? kept.mode : "auto"
    property bool dark: mode === "dark" || mode === "auto" && Application.styleHints.colorScheme === Qt.Dark
    property bool still: kept.still || Application.styleHints.accessibility.motionPreference === Qt.MotionPreference.ReducedMotion
    readonly property string family: "Roboto"
    readonly property string mono: "Roboto Mono"

    readonly property color page: dark ? "#07191D" : "#F4FBFA"
    readonly property color ink: dark ? "#E6F3F2" : "#0B2A30"
    readonly property color soft: dark ? "#A6C0C2" : "#47636A"
    readonly property color line: dark ? "#1D383E" : "#D6E5E4"
    readonly property color accent: dark ? "#93D3D9" : "#0E4A54"
    readonly property color accentInk: dark ? "#07272D" : "#F4FBFA"
    readonly property color chosen: dark ? "#1E535D" : "#C9E4E6"
    readonly property color chosenSoft: dark ? "#CFE6E6" : "#2F4D54"
    readonly property color warn: dark ? "#FFC04D" : "#7A4A08"
    readonly property color bad: dark ? "#FFB4A3" : "#A3331C"
    readonly property color good: dark ? "#9BD9B9" : "#175A3D"
    readonly property color edge: dark ? "#8FA9AC" : "#5B757A"
    readonly property color bar: dark ? "#102A30" : "#0E4A54"
    readonly property color barChosen: dark ? "#1D383E" : "#1D616C"
    readonly property color barSoft: dark ? "#A6C0C2" : "#CFE6E6"
    readonly property color tab: dark ? "#93D3D9" : "#F4FBFA"
    readonly property color tabInk: dark ? "#07272D" : "#0B3840"
    readonly property color dots: dark ? "#3B6169" : "#B9D6D7"
    readonly property color hop: dark ? "#FFC04D" : "#E5A32C"
    readonly property color block: dark ? "#132E34" : "#D6E5E4"
    readonly property color tip: dark ? "#E6F3F2" : "#0B3840"
    readonly property color tipInk: dark ? "#0B2A30" : "#F4FBFA"
    readonly property color tipSoft: dark ? "#3C5960" : "#CFE6E6"
    readonly property color amber: "#FFC04D"
    readonly property color teal: "#0E4A54"
    readonly property color deep: "#0B3840"
    readonly property color mist: "#F4FBFA"

    property Settings kept: Settings { category: "Look"; property string mode: "auto"; property bool still: false }

    // Kept between starts: "cover" or "always". "session" lasts until the app is closed.
    property string details: shots.details === "always" ? "always" : "cover"
    property bool peeking: false
    readonly property bool covered: details === "cover" && !peeking
    property Settings shots: Settings { category: "Screenshots"; property string details: "cover" }
    function choose(how) { details = how; shots.details = how === "always" ? "always" : "cover" }
    function shown(text) { return covered && text.length > 0 ? "••••••••••" : text }
}
