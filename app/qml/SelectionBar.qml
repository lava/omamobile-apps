// SPDX-License-Identifier: MIT
import QtQuick
import Omakit

Rectangle {
    height: ui.barHeight
    color: theme.surface
    IconButton {
        id: end
        objectName: "endSelection"
        x: 6; anchors.verticalCenter: parent.verticalCenter
        glyph: "close"; text: qsTr("End selection")
        onTapped: selection.clear()
    }
    Txt {
        objectName: "selectionCount"
        anchors { left: end.right; leftMargin: 4; right: actions.left; rightMargin: 4; verticalCenter: parent.verticalCenter }
        text: qsTr("%1 selected").arg(selection.count)
        size: 17; font.weight: Font.DemiBold; elide: Text.ElideRight
    }
    Row {
        id: actions
        anchors { right: parent.right; rightMargin: 6; verticalCenter: parent.verticalCenter }
        IconButton { visible: app.canShare; objectName: "selShare"; glyph: "share"; text: qsTr("Share"); onTapped: shell.share(selection.ids) }
        IconButton { objectName: "selTrash"; glyph: "trash"; text: qsTr("Move to the trash"); onTapped: shell.trash(selection.ids) }
    }
}
