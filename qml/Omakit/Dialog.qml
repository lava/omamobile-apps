// SPDX-License-Identifier: MIT
// A panel in the middle. With the on-screen keyboard up the window is short, so all of it can scroll.
import QtQuick

Shade {
    id: dialog
    property string title
    default property alias content: column.data
    onDismissed: shell.closeOverlay()
    panel: Rectangle {
        objectName: "panel"
        width: Math.min(dialog.width - 40, 440)
        height: Math.min(column.implicitHeight + 40, dialog.height - 24)
        anchors.centerIn: parent
        color: theme.background
        radius: ui.radius(width, height)
        MouseArea { anchors.fill: parent }
        Rectangle { anchors.fill: parent; radius: parent.radius; color: theme.raised; border.width: 1; border.color: theme.separator }
        Flickable {
            anchors.fill: parent; anchors.margins: 20
            clip: contentHeight > height
            contentHeight: column.implicitHeight
            boundsBehavior: Flickable.StopAtBounds
            Column {
                id: column
                width: parent.width
                spacing: 16
                Txt { width: parent.width; text: dialog.title; size: 18; font.weight: Font.DemiBold; wrapMode: Text.Wrap }
            }
        }
    }
}
