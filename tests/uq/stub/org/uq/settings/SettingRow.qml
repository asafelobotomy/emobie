// uq-pagetest 1.1.0
// Test stand-in for uQ Settings' SettingRow: a label on the left, the row's controls on the
// right. `highlight` equal to `settingId` makes it flash in Settings; here it only sets
// `flashing`. `help` is a "?" tooltip after the label in Settings, `iconName` an icon before it and
// `wideControls` lets the controls take the row's width; here they are only kept.
import QtQuick
import QtQuick.Layouts

Item {
    id: row

    property string settingId
    property string label
    property string help: ""
    property string iconName: ""
    property bool wideControls: false
    property string highlight
    readonly property bool flashing: highlight !== "" && highlight === settingId
    default property alias content: slot.data

    implicitWidth: layout.implicitWidth
    implicitHeight: layout.implicitHeight

    RowLayout {
        id: layout
        anchors.fill: parent

        UqLabel {
            text: row.label
            Layout.fillWidth: true
        }
        RowLayout {
            id: slot
        }
    }
}
