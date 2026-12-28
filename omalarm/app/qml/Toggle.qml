// SPDX-License-Identifier: MIT
import QtQuick
import Omakit

Press {
    id: control
    property bool on: false
    implicitWidth: 72; implicitHeight: 56
    contentItem: Item {
        Rectangle {
            anchors.centerIn: parent
            width: 48; height: 28
            radius: theme.radius > 0 ? 14 : 0
            color: control.on ? theme.accent : theme.surface
            border.width: control.on ? 0 : 2
            border.color: control.visualFocus ? theme.accent : ui.detail
            Rectangle {
                x: control.on ? parent.width - width - 4 : 5
                anchors.verticalCenter: parent.verticalCenter
                width: control.on ? 20 : 16; height: width
                radius: theme.radius > 0 ? width / 2 : 0
                color: control.on ? theme.onAccent : ui.detail
                Behavior on x { NumberAnimation { duration: 90 } }
            }
        }
    }
    Accessible.role: Accessible.CheckBox
    Accessible.checked: on
}
