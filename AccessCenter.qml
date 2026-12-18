import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
Dialog {
 id: center
 objectName: "aiAccessCenter"
 title: "AI Access Center"
 modal: true
 standardButtons: Dialog.Close
 width: Math.min(540, parent ? parent.width - 24 : 540)
 height: Math.min(440, parent ? parent.height - 24 : 440)
 anchors.centerIn: parent
 property bool withdrawn: false
 onOpened: { scenario.currentIndex = 0; withdrawn = false }
 contentItem: ScrollView {
  clip: true
  contentWidth: availableWidth
  ColumnLayout {
   width: center.availableWidth
   spacing: 12
   Label { text: "Claude / AI interoperability"; font.bold: true; font.pixelSize: 20; wrapMode: Text.WordWrap; Layout.fillWidth: true }
   Label { text: "OFFLINE REHEARSAL — no connector, account, device access or authorization."; font.bold: true; wrapMode: Text.WordWrap; Layout.fillWidth: true }
   Label { text: "Choose a synthetic consent scenario."; wrapMode: Text.WordWrap; Layout.fillWidth: true }
   ComboBox { id: scenario; objectName: "previewScenario"; Accessible.name: "Synthetic consent scenario"; model: ["Example inventory disclosure","Example change proposal","Unknown resource","Expired consent"]; Layout.fillWidth: true }
   Label { objectName: "previewOutcome"; text: accessPreview.outcome(scenario.currentIndex,center.withdrawn); textFormat: Text.PlainText; Accessible.name: text; wrapMode: Text.WordWrap; Layout.fillWidth: true }
   Button { objectName: "withdrawPreview"; text: "Simulate consent withdrawal"; enabled: !center.withdrawn; Layout.fillWidth: true; onClicked: center.withdrawn=true }
   Button { text: "Reset rehearsal"; Layout.fillWidth: true; onClicked: {center.withdrawn=false;scenario.currentIndex=0} }
   Label { text: "All examples remain in memory. Nothing is transmitted, applied, or saved."; wrapMode: Text.WordWrap; Layout.fillWidth: true }
  }
 }
}
