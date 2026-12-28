// SPDX-License-Identifier: MIT
import QtQuick

Rectangle {
    property bool on: false
    property bool round: false
    width: 24; height: 24
    radius: round ? 12 : ui.radius(8, 8)
    color: on ? theme.accent : "transparent"
    border.width: on ? 0 : 2
    border.color: ui.detail
    Icon { anchors.centerIn: parent; size: 18; name: parent.on ? "check" : ""; color: theme.onAccent }
}
