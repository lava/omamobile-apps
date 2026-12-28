// SPDX-License-Identifier: MIT
import QtQuick
import Omakit

Rectangle {
    id: bar
    readonly property bool roomy: width >= 350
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
        text: width > ui.px(17) * 8 ? qsTr("%1 selected").arg(selection.count) : selection.count
        size: 17; font.weight: Font.DemiBold; elide: Text.ElideRight; fontSizeMode: Text.HorizontalFit; minimumPixelSize: 10
        Accessible.name: qsTr("%1 selected").arg(selection.count)
    }
    Row {
        id: actions
        anchors { right: parent.right; rightMargin: 6; verticalCenter: parent.verticalCenter }
        IconButton { visible: !app.inTrash; objectName: "selCopy"; glyph: "copy"; text: qsTr("Copy"); onTapped: shell.act("copy", selection.ids) }
        IconButton { visible: !app.inTrash; objectName: "selCut"; glyph: "cut"; text: qsTr("Cut"); onTapped: shell.act("cut", selection.ids) }
        IconButton { visible: !app.inTrash && bar.roomy && shell.canShare; objectName: "selShare"; glyph: "share"; text: qsTr("Share"); onTapped: shell.act("share", selection.ids) }
        IconButton { visible: app.inTrash; objectName: "selRestore"; glyph: "restore"; text: qsTr("Restore"); onTapped: shell.act("restore", selection.ids) }
        IconButton {
            objectName: "selDelete"
            glyph: app.inTrash ? "delete-forever" : "trash"
            text: app.inTrash ? qsTr("Delete for ever") : qsTr("Delete")
            onTapped: shell.act(app.inTrash ? "forever" : "trash", selection.ids)
        }
        IconButton { visible: shell.moreForChosen; objectName: "selMore"; glyph: "more"; text: qsTr("More"); onTapped: shell.show("chosen") }
    }
}
