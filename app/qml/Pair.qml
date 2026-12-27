// SPDX-License-Identifier: MIT
// The two buttons that end a dialog: side by side, or stacked where the words need the room.
import QtQuick
import QtQuick.Layouts

GridLayout {
    id: pair
    property alias cancelText: no.text
    property alias acceptText: yes.text
    property alias acceptEnabled: yes.enabled
    property alias danger: yes.danger
    signal cancelled
    signal accepted
    readonly property bool stacked: 2 * Math.max(no.implicitWidth, yes.implicitWidth) + columnSpacing > width
    columns: stacked ? 1 : 2
    columnSpacing: 12; rowSpacing: 8
    PushButton {
        id: no
        objectName: "cancelButton"
        text: qsTr("Cancel")
        Layout.fillWidth: true; Layout.preferredWidth: 1
        Layout.row: pair.stacked ? 1 : 0; Layout.column: 0
        onTapped: pair.cancelled()
    }
    PushButton {
        id: yes
        objectName: "acceptButton"
        primary: !danger
        Layout.fillWidth: true; Layout.preferredWidth: 1
        Layout.row: 0; Layout.column: pair.stacked ? 0 : 1
        onTapped: pair.accepted()
    }
}
