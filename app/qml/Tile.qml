// SPDX-License-Identifier: MIT
// One photo in the grid. It only shows; all touches are the grid's.
import QtQuick
import Omakit

Item {
    id: tile
    property string fileId
    property string version
    property string name
    property bool video: false
    property bool selecting: false
    property bool selected: false
    property bool lit: false

    Rectangle { anchors.fill: parent; color: tile.selected ? theme.selection : theme.surface }
    Icon {
        anchors.centerIn: parent
        visible: picture.status !== Image.Ready
        name: tile.fileId ? tile.video ? "video" : "image" : ""
        color: ui.detail
        size: Math.min(32, tile.width / 3)
    }
    Image {
        id: picture
        anchors { fill: parent; margins: tile.selected ? Math.round(tile.width * .1) : 0 }
        source: tile.video ? "" : shell.thumbUrl(tile.fileId, tile.version)
        fillMode: Image.PreserveAspectCrop
        asynchronous: true
        smooth: true
    }
    // What a video is called says more than one icon among many.
    Txt {
        anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: 6 }
        visible: tile.video && tile.width >= 90
        text: tile.name; size: 10.5; color: ui.detail; elide: Text.ElideMiddle; horizontalAlignment: Text.AlignHCenter
    }
    Rectangle { anchors.fill: parent; color: theme.pressed; visible: tile.lit }
    Rectangle { anchors.fill: parent; color: "transparent"; border.width: 2; border.color: theme.accent; visible: tile.selected }
    Rectangle { // so that the tick is seen on any picture
        x: 6; y: 6; width: 24; height: 24; radius: 4
        visible: tile.selecting
        color: theme.background; opacity: .65
    }
    Tick { x: 6; y: 6; visible: tile.selecting; on: tile.selected }

    Accessible.role: Accessible.ListItem
    Accessible.name: name
    Accessible.selected: selected
}
