import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Dialogs
ApplicationWindow {
 id: window
 width: 1024; height: 720
 minimumWidth: 320; minimumHeight: 480
 visible: true
 title: "GoreeCloud Commander"
 property bool compact: width < 680
 color: palette.window
 AccessCenter { id: accessCenter }
 FileDialog {
  id: picker
  title: "Import local inventory JSON"
  nameFilters: ["JSON files (*.json)"]
  fileMode: FileDialog.OpenFile
  onAccepted: inventory.importFile(selectedFile)
 }
 Timer { interval: 60000; running: true; repeat: true; onTriggered: inventory.refresh() }
 ColumnLayout {
  anchors.fill: parent; anchors.margins: window.compact ? 12 : 24
  spacing: 12
  Label { text: "GOREECLOUD / DEVELOPMENT PREVIEW"; font.bold: true; font.pixelSize: 12; color: palette.windowText }
  Label { text: "Commander"; font.pixelSize: window.compact ? 30 : 40; font.bold: true }
  Label { text: "Offline device inventory. No live connections."; wrapMode: Text.WordWrap; Layout.fillWidth: true }
  Button { objectName: "aiAccessButton"; text: "AI Access Center (rehearsal)"; Accessible.name: text; Layout.fillWidth: true; onClicked: accessCenter.open() }
  GridLayout {
   columns: window.compact ? 1 : 3; Layout.fillWidth: true
   Button { objectName: "demoButton"; text: "Load examples"; Accessible.name: text; Layout.fillWidth: true; onClicked: inventory.loadDemo() }
   Button { text: "Import JSON"; Accessible.name: "Import local JSON"; Layout.fillWidth: true; onClicked: picker.open() }
   Button { objectName: "clearButton"; text: "Clear inventory"; Accessible.name: text; Layout.fillWidth: true; onClicked: { inventory.clear(); search.text=""; filter.currentIndex=0 } }
  }
  Label { text: inventory.source + " · " + inventory.total + " records"; wrapMode: Text.WordWrap; Layout.fillWidth: true; font.bold: true }
  Label { text: inventory.notice; wrapMode: Text.WordWrap; Layout.fillWidth: true; Accessible.name: text }
  GridLayout {
   columns: window.compact ? 1 : 2; Layout.fillWidth: true
   TextField { id: search; placeholderText: "Search name or platform"; Accessible.name: "Search devices"; Layout.fillWidth: true; maximumLength: 80; onTextChanged: inventory.setFilter(text,filter.currentText) }
   ComboBox { id: filter; model: ["all","healthy","degraded","offline","unknown","stale"]; Accessible.name: "Filter status"; Layout.fillWidth: true; onCurrentTextChanged: inventory.setFilter(search.text,currentText) }
  }
  Label {
   objectName: "observationSummary"
   text: "All observations: Healthy " + inventory.counts.healthy + " · Degraded " + inventory.counts.degraded + " · Offline " + inventory.counts.offline + " · Unknown " + inventory.counts.unknown + " · Stale " + inventory.counts.stale
   textFormat: Text.PlainText
   wrapMode: Text.WordWrap
   Layout.fillWidth: true
   Accessible.name: text
  }
  Label { text: inventory.rows.length + " shown"; font.bold: true }
  ListView {
   id: list; objectName: "inventoryList"; Layout.fillWidth: true; Layout.fillHeight: true; clip: true; spacing: 6
   model: inventory.rows
   ScrollBar.vertical: ScrollBar {}
   delegate: Frame {
    required property var modelData
    width: ListView.view.width
    objectName: "inventoryRow"
    contentItem: ColumnLayout {
     spacing: 4
     Label { text: modelData.name; textFormat: Text.PlainText; font.bold: true; wrapMode: Text.WrapAnywhere; Layout.fillWidth: true }
     Label { text: modelData.platform + " · Reported: " + modelData.health; textFormat: Text.PlainText; wrapMode: Text.WordWrap; Layout.fillWidth: true }
     Label { objectName: "observationStatus"; text: "Assessment: " + modelData.status; textFormat: Text.PlainText; wrapMode: Text.WordWrap; Layout.fillWidth: true }
     Label { text: "Observed (UTC): " + modelData.observedAt; textFormat: Text.PlainText; wrapMode: Text.WrapAnywhere; Layout.fillWidth: true }
    }
   }
   Label { anchors.centerIn: parent; visible: list.count===0; text: "No matching records"; color: palette.windowText }
  }
  Label { text: "Local memory only • Observations ≥24 hours old are stale"; wrapMode: Text.WordWrap; Layout.fillWidth: true; font.pixelSize: 12 }
 }
}