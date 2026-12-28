// SPDX-License-Identifier: MIT
// What lies under a sheet, drawer or dialog: dims the page, takes every touch, and closes on a tap.
// For a moment after opening it also covers the panel, so the second half of a double tap hits nothing.
import QtQuick

Item {
    id: shade
    default property alias panel: holder.data
    property bool closable: true
    readonly property bool armed: !arming.running
    signal dismissed
    function rearm() { arming.restart() }
    anchors.fill: parent
    Rectangle { anchors.fill: parent; color: theme.scrim }
    // Themes may have a very faint scrim; this keeps the panel apart from the page.
    Rectangle { anchors.fill: parent; color: "#000"; opacity: .25 }
    MouseArea { anchors.fill: parent; onClicked: if (shade.closable && shade.armed) shade.dismissed() }
    Item { id: holder; anchors.fill: parent }
    MouseArea { anchors.fill: parent; visible: !shade.armed; preventStealing: true }
    Timer { id: arming; interval: 250; running: true }
}
