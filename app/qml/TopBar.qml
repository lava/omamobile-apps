// SPDX-License-Identifier: MIT
import QtQuick
import Omakit

Item {
    id: bar
    readonly property bool menu: shell.page.list !== undefined || app.undoLabel !== ""
    height: ui.barHeight
    IconButton {
        id: up
        objectName: "upButton"
        x: 6; anchors.verticalCenter: parent.verticalCenter
        visible: shell.inAlbum
        glyph: "back"; text: qsTr("Back")
        onTapped: shell.back()
    }
    Txt {
        objectName: "title"
        anchors { left: up.visible ? up.right : parent.left; leftMargin: up.visible ? 8 : 20; right: note.left; rightMargin: 8; verticalCenter: parent.verticalCenter }
        text: shell.inAlbum ? app.albumLabel : shell.tab === "albums" ? qsTr("Albums") : qsTr("Photos")
        size: 18; font.weight: Font.DemiBold; elide: Text.ElideMiddle
    }
    // Only while dates are being read, which takes a moment the first time.
    Txt {
        id: note
        objectName: "progress"
        anchors { right: more.visible ? more.left : parent.right; rightMargin: more.visible ? 4 : 20; verticalCenter: parent.verticalCenter }
        text: app.waiting > 0 && bar.width >= 340 ? qsTr("%1 to go").arg(app.waiting) : ""
        size: 12.5; color: ui.detail
    }
    IconButton {
        id: more
        objectName: "moreButton"
        anchors { right: parent.right; rightMargin: 6; verticalCenter: parent.verticalCenter }
        visible: bar.menu
        glyph: "more"; text: qsTr("More")
        onTapped: shell.show("menu")
    }
}
