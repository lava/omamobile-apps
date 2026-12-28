// SPDX-License-Identifier: MIT
// A panel from the bottom edge. It is never taller than the window, and scrolls inside when it must.
import QtQuick

Shade {
    id: sheet
    property string title
    property string subtitle
    default property alias content: column.data
    onDismissed: shell.closeOverlay()
    panel: Rectangle {
        id: box
        objectName: "panel"
        width: Math.min(sheet.width, 520)
        height: Math.min(head.height + column.implicitHeight + 16, sheet.height - 40)
        x: (sheet.width - width) / 2
        property real away
        y: sheet.height - height * (1 - away)
        NumberAnimation on away { from: 1; to: 0; duration: 130; easing.type: Easing.OutCubic }
        color: theme.background
        MouseArea { anchors.fill: parent }
        Rectangle { anchors.fill: parent; color: theme.raised }
        Line {}
        Column {
            id: head
            x: 20; width: parent.width - 40
            topPadding: sheet.title ? 20 : 8; bottomPadding: sheet.title ? 12 : 0
            spacing: 4
            Txt { visible: text; width: parent.width; text: sheet.title; size: 17; font.weight: Font.DemiBold; elide: Text.ElideMiddle }
            Txt { visible: text; width: parent.width; text: sheet.subtitle; size: 12.5; color: ui.detail; elide: Text.ElideRight }
        }
        Flickable {
            anchors { left: parent.left; right: parent.right; top: head.bottom; bottom: parent.bottom; bottomMargin: 8 }
            clip: true
            contentHeight: column.implicitHeight + 8
            boundsBehavior: Flickable.StopAtBounds
            Column { id: column; width: parent.width }
        }
    }
}
