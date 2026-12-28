// SPDX-License-Identifier: MIT
import QtQuick

Press {
    id: control
    property string glyph
    property color tint: theme.foreground
    width: 48; height: 48
    opacity: enabled ? 1 : .4
    background: Rectangle {
        color: control.lit ? theme.pressed : "transparent"
        radius: ui.radius(width, height)
        border.width: control.visualFocus ? 1 : 0
        border.color: theme.accent
    }
    contentItem: Item {
        Icon { anchors.centerIn: parent; name: control.glyph; color: control.tint }
    }
}
