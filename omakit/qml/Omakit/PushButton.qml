// SPDX-License-Identifier: MIT
// After SettingsButton.qml of omamobile-settings (MIT).
import QtQuick

Press {
    id: control
    property bool primary: false
    property bool danger: false
    property bool quiet: false
    readonly property color ink: danger ? theme.error : primary ? theme.onAccent : theme.foreground
    implicitWidth: Math.max(80, label.implicitWidth + 32)
    implicitHeight: Math.max(48, label.implicitHeight + 24)
    opacity: enabled ? 1 : .45
    background: Rectangle {
        radius: ui.radius(width, height)
        color: control.primary ? theme.accent : control.quiet ? "transparent" : theme.surface
        border.width: control.primary || (control.quiet && !control.visualFocus) ? 0 : 1
        border.color: control.danger ? theme.error : control.visualFocus ? theme.accent : theme.separator
        Rectangle { anchors.fill: parent; radius: parent.radius; color: theme.pressed; visible: control.lit }
    }
    contentItem: Item {
        Txt {
            id: label
            anchors.centerIn: parent
            width: Math.min(implicitWidth, parent.width - 16)
            text: control.text; color: control.ink
            horizontalAlignment: Text.AlignHCenter
            elide: Text.ElideRight
        }
    }
}
