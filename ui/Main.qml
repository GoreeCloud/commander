import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtQuick.Templates as T
import QtQml

ApplicationWindow {
    id: window
    width: 1280; height: 800
    minimumWidth: 360; minimumHeight: 560
    visible: true
    title: "GoreeCloud Commander"
    // The app draws its own frame, so moving and resizing is handed to the system from here.
    flags: Qt.Window | Qt.FramelessWindowHint
    color: Look.page
    property string place: "access"
    property string grant: ""
    property string grantName: ""
    property string section: ""
    property string picked: ""
    property string news: ""
    property bool sure: false
    readonly property bool guiding: !Choices.guide.done
    readonly property bool narrow: width < 760
    readonly property bool wide: width >= 1180
    readonly property var places: [["access", "Access"], ["run", "Running"], ["receipts", "Receipts"], ["settings", "Settings"]]
    function go(to) { grant = ""; grantName = ""; section = ""; picked = ""; news = ""; place = to }
    function guided(to) { Choices.guide.step = 0; Choices.guide.done = true; go(to); if (!Tally.kept.opened) Tally.add("opened") }
    function act(name) {
        if (guiding && name !== "close") return
        if (name === "close") close()
        else if (name === "stop") { if (!owner.stopped) sure = true }
        else if (name === "keys") { go("settings"); section = "keys" }
        else if (name === "search") { if (place !== "settings") go("receipts"); Qt.callLater(() => { if (body.item && body.item.seek) body.item.seek() }) }
        else go(name)
    }
    Component.onCompleted: Tally.add("opened")
    Connections {
        target: owner
        function onGiven(key) {
            const p = owner.permissions.find(p => p.key === key)
            window.go("access"); window.picked = key; Tally.add("given")
            window.news = p ? "Allowed for " + owner.client + ": " + p.title + " in " + Look.shown(p.place) + ". It ends on " + p.untilLong + "." + (key.startsWith("mesh-policy.json|") ? "" : " Mesh still has to let it through.") : ""
        }
    }

    component Goto: T.Button {
        id: to
        required property var modelData
        readonly property bool on: window.place === modelData[0] || modelData[0] === "access" && window.place === "give"
        readonly property int count: modelData[0] === "run" ? owner.running.length : 0
        objectName: "go-" + modelData[0]
        Accessible.name: modelData[1] + (count ? ", " + count : "")
        Accessible.checked: on
        onClicked: window.go(modelData[0])
    }


    Loader { anchors.fill: parent; active: window.guiding; focus: active; sourceComponent: GuidePage { app: window; onFinished: to => window.guided(to) } }
    RowLayout {
        visible: !window.guiding
        anchors.fill: parent; anchors.margins: window.narrow ? 0 : 12
        spacing: 0
        Rectangle {
            visible: !window.narrow
            Layout.preferredWidth: 228; Layout.fillHeight: true
            radius: 26; color: Look.bar
            Accessible.role: Accessible.Pane; Accessible.name: "Commander"
            ColumnLayout {
                anchors { fill: parent; topMargin: 20; bottomMargin: 16; leftMargin: 12; rightMargin: 12 }
                spacing: 4
                Row {
                    Layout.leftMargin: 8; Layout.bottomMargin: 16
                    spacing: 12
                    Image { source: "qrc:/commander/com.goreecloud.commander.svg"; sourceSize: Qt.size(44, 44); width: 44; height: 44; Accessible.ignored: true }
                    Words { text: "Commander"; color: Look.mist; font.pixelSize: 20; font.weight: Font.DemiBold; anchors.verticalCenter: parent.verticalCenter; wrapMode: Text.NoWrap }
                }
                Repeater {
                    model: window.places
                    Goto {
                        id: item
                        Layout.fillWidth: true; implicitHeight: 46
                        background: Rectangle { radius: 16; color: item.on ? Look.tab : item.hovered ? Look.barChosen : "transparent"; border.width: item.visualFocus ? 2 : 0; border.color: item.on ? Look.ink : Look.mist }
                        contentItem: RowLayout {
                            spacing: 12
                            Picture { Layout.leftMargin: 14; name: item.modelData[0]; tint: item.on ? Look.tabInk : Look.mist }
                            Words { Layout.fillWidth: true; text: item.modelData[1]; color: item.on ? Look.tabInk : Look.mist; font.pixelSize: 15; font.weight: item.on ? Font.DemiBold : Font.Medium; Accessible.ignored: true }
                            Rectangle { visible: item.count > 0; Layout.rightMargin: 14; implicitWidth: Math.max(22, number.implicitWidth + 12); implicitHeight: 22; radius: 11; color: Look.amber
                                Words { id: number; anchors.centerIn: parent; text: item.count; color: "#0B2A30"; font.pixelSize: 13; font.weight: Font.Bold; Accessible.ignored: true } }
                        }
                    }
                }
                Item { Layout.fillHeight: true }
                Words { visible: owner.device !== ""; Layout.leftMargin: 14; Layout.bottomMargin: 4; text: "Computers"; color: Look.barSoft; font.pixelSize: 13; lineHeight: 18 }
                Rectangle {
                    visible: owner.device !== ""
                    Layout.fillWidth: true; implicitHeight: 52; radius: 16; color: Look.barChosen
                    Row {
                        anchors { left: parent.left; leftMargin: 14; verticalCenter: parent.verticalCenter } spacing: 12
                        Picture { name: "computer"; tint: Look.mist; anchors.verticalCenter: parent.verticalCenter }
                        Column {
                            Words { width: 146; text: owner.device; color: Look.mist; font.pixelSize: 15; lineHeight: 20; font.weight: Font.Medium; elide: Text.ElideRight; wrapMode: Text.NoWrap }
                            Words { text: "This computer"; color: Look.barSoft; font.pixelSize: 13; lineHeight: 17 }
                        }
                    }
                }
            }
        }
        ColumnLayout {
            Layout.fillWidth: true; Layout.fillHeight: true
            Layout.leftMargin: window.narrow ? 20 : 32; Layout.rightMargin: window.narrow ? 20 : 0
            spacing: 0
            Item {
                Layout.fillWidth: true; Layout.topMargin: window.narrow ? 8 : 0; Layout.rightMargin: window.narrow ? -12 : -2
                implicitHeight: 44
                DragHandler { target: null; onActiveChanged: if (active) window.startSystemMove() }
                TapHandler { onDoubleTapped: window.visibility === Window.Maximized ? window.showNormal() : window.showMaximized() }
                Row {
                    visible: window.narrow; spacing: 10; anchors.verticalCenter: parent.verticalCenter
                    Image { source: "qrc:/commander/com.goreecloud.commander.svg"; sourceSize: Qt.size(32, 32); width: 32; height: 32; Accessible.ignored: true }
                    Words { text: "Commander"; font.pixelSize: 17; font.weight: Font.DemiBold; anchors.verticalCenter: parent.verticalCenter; wrapMode: Text.NoWrap }
                }
                WindowDots { target: window; anchors.right: parent.right }
            }
            Rectangle {
                visible: window.sure
                Layout.fillWidth: true; Layout.topMargin: window.narrow ? 10 : 0; Layout.rightMargin: window.narrow ? 0 : 12; Layout.bottomMargin: 14
                implicitHeight: sureText.implicitHeight + sureButtons.height + 38; radius: 22; color: Look.block
                Accessible.role: Accessible.AlertMessage; Accessible.name: sureText.text
                onVisibleChanged: if (visible) Qt.callLater(() => sureYes.forceActiveFocus(Qt.TabFocusReason))
                Words { id: sureText; x: 20; y: 14; width: parent.width - 40; text: "Stop everything now? Nobody can use this computer until you turn it on again."; font.weight: Font.Medium }
                Row {
                    id: sureButtons
                    x: 20; y: sureText.y + sureText.height + 10; spacing: 12
                    Push { id: sureYes; objectName: "sureYes"; text: "Stop everything"; kind: "amber"; picture: "stop"; onClicked: { window.sure = false; window.go("access"); if (owner.stopEverything()) Tally.add("stoppedAll") } }
                    Push { objectName: "sureNo"; text: "Go on"; onClicked: window.sure = false }
                }
            }
            Rectangle {
                visible: owner.notice !== "" || owner.trouble !== "" || owner.partlyStopped
                Layout.fillWidth: true; Layout.topMargin: window.narrow ? 10 : 0; Layout.rightMargin: window.narrow ? 0 : 12; Layout.bottomMargin: 14
                implicitHeight: Math.max(64, note.implicitHeight + 28); radius: 22; color: Look.block
                Accessible.role: Accessible.AlertMessage; Accessible.name: note.text
                Words {
                    id: note
                    anchors { left: parent.left; leftMargin: 20; right: fine.visible ? fine.left : parent.right; rightMargin: 16; verticalCenter: parent.verticalCenter }
                    text: owner.notice || (owner.trouble ? "Commander can’t trust " + owner.trouble + ", so nothing in it is allowed. It is damaged, or others could change it." : "Only a part of the access is stopped.")
                }
                Push { id: fine; visible: owner.notice !== "" || owner.partlyStopped; anchors { right: parent.right; rightMargin: 8; verticalCenter: parent.verticalCenter } text: owner.notice !== "" ? "OK" : "Stop the rest"; onClicked: owner.notice !== "" ? owner.dismissNotice() : owner.stopEverything() }
            }
            Loader {
                id: body
                objectName: "body"
                Layout.fillWidth: true; Layout.fillHeight: true; Layout.topMargin: window.narrow ? 14 : 0; Layout.rightMargin: window.narrow ? -12 : 0
                sourceComponent: window.place === "run" ? runningPage : window.place === "receipts" ? receiptsPage : window.place === "settings" ? settingsPage : window.place === "give" && !owner.stopped ? givePage : owner.stopped ? stoppedPage : owner.permissions.length ? accessPage : emptyPage
            }
            Rectangle {
                visible: window.narrow
                Layout.fillWidth: true; Layout.leftMargin: -8; Layout.rightMargin: -8; Layout.topMargin: 8; Layout.bottomMargin: 12
                implicitHeight: 64; radius: 26; color: Look.bar
                RowLayout {
                    anchors.fill: parent; anchors.margins: 6; spacing: 4
                    Repeater {
                        model: window.narrow ? window.places : []
                        Goto {
                            id: small
                            Layout.fillWidth: true; Layout.fillHeight: true; Layout.preferredWidth: 1
                            background: Rectangle { radius: 20; color: small.on ? Look.tab : "transparent"; border.width: small.visualFocus ? 2 : 0; border.color: small.on ? Look.ink : Look.mist }
                            contentItem: Item {
                                Column {
                                    anchors.centerIn: parent; spacing: 2
                                    Picture { anchors.horizontalCenter: parent.horizontalCenter; name: small.modelData[0]; size: 20; tint: small.on ? Look.tabInk : Look.mist }
                                    Words { text: small.modelData[1]; font.pixelSize: 12; lineHeight: 16; font.weight: Font.DemiBold; color: small.on ? Look.tabInk : Look.mist; wrapMode: Text.NoWrap; Accessible.ignored: true }
                                }
                                Rectangle { visible: small.count > 0; width: 10; height: 10; radius: 5; color: Look.amber; x: parent.width / 2 + 12; y: 4 }
                            }
                        }
                    }
                }
            }
        }
    }
    Component { id: accessPage; AccessPage { narrow: window.narrow; wide: window.wide; picked: window.picked; news: window.news; onGive: window.go("give"); onHeard: window.news = ""; onReceipts: (grant, name) => { window.place = "receipts"; window.grant = grant; window.grantName = name } } }
    Component { id: runningPage; RunningPage { narrow: window.narrow } }
    Component { id: receiptsPage; ReceiptsPage { narrow: window.narrow; grant: window.grant; grantName: window.grantName } }
    Component { id: settingsPage; SettingsPage { narrow: window.narrow; section: window.section; onGuide: { Choices.guide.step = 0; Choices.guide.done = false } onTips: { Choices.tipsAgain(); window.go("access") } onReceipts: window.go("receipts") } }
    Component { id: stoppedPage; StoppedPage { narrow: window.narrow; onEndedOnes: window.go("run") } }
    Component { id: emptyPage; EmptyPage { narrow: window.narrow; onGive: window.go("give"); onGuide: { Choices.guide.step = 0; Choices.guide.done = false } } }

    Component { id: givePage; GivePage { narrow: window.narrow; onGone: window.go("access") } }
    TipLayer { anchors.fill: parent; app: window; z: 5 }

    Instantiator {
        model: Choices.actions
        Shortcut { required property var modelData; sequence: Choices.keysOf(modelData.name); enabled: !Choices.listening && sequence !== ""; onActivated: window.act(modelData.name) }
    }

    // The edges, for resizing.
    Repeater {
        model: window.visibility === Window.Maximized ? [] : [Qt.TopEdge, Qt.BottomEdge, Qt.LeftEdge, Qt.RightEdge, Qt.TopEdge | Qt.LeftEdge, Qt.TopEdge | Qt.RightEdge, Qt.BottomEdge | Qt.LeftEdge, Qt.BottomEdge | Qt.RightEdge]
        MouseArea {
            required property int modelData
            readonly property bool l: modelData & Qt.LeftEdge
            readonly property bool r: modelData & Qt.RightEdge
            readonly property bool t: modelData & Qt.TopEdge
            readonly property bool b: modelData & Qt.BottomEdge
            readonly property int grip: (l || r) && (t || b) ? 10 : 5
            parent: window.contentItem; z: 10
            x: r ? window.width - grip : 0; y: b ? window.height - grip : 0
            width: l || r ? grip : window.width; height: t || b ? grip : window.height
            cursorShape: (l && t) || (r && b) ? Qt.SizeFDiagCursor : (r && t) || (l && b) ? Qt.SizeBDiagCursor : l || r ? Qt.SizeHorCursor : Qt.SizeVerCursor
            onPressed: window.startSystemResize(modelData)
        }
    }
}
