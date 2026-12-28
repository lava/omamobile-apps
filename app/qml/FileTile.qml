// SPDX-License-Identifier: MIT
import QtQuick
import Omakit

Item {
    id: tile
    objectName: "fileTile"
    required property int index
    required property string fileId
    required property string name
    required property string detail
    required property string where
    required property string kind
    required property string iconSource
    required property string thumbSource
    required property bool isDir
    required property bool isLink
    required property bool broken
    required property bool hidden
    required property bool selected
    readonly property alias lit: touch.lit
    width: GridView.view ? GridView.view.cellWidth : 0
    height: GridView.view ? GridView.view.cellHeight : 0
    opacity: shell.dimmed(tile) ? .4 : 1
    GridView.onPooled: touch.reset()

    Item {
        anchors.fill: parent; anchors.margins: 6
        Rectangle {
            anchors.fill: parent
            radius: ui.radius(width, height)
            readonly property bool marked: shell.revealedId === tile.fileId || shell.markedIds.includes(tile.fileId)
            color: tile.selected || shell.markedIds.includes(tile.fileId) ? theme.selection : theme.surface
            border.width: tile.selected || marked ? 2 : 0
            border.color: theme.accent
            Rectangle { anchors.fill: parent; radius: parent.radius; color: theme.pressed; visible: touch.lit }
        }
        FileTouch { id: touch; objectName: "touch"; anchors.fill: parent; entry: tile }
        FilePicture {
            anchors { left: parent.left; right: parent.right; top: parent.top; bottom: foot.top; margins: 2 }
            entry: tile
            iconSize: 56; thumbSize: 384
        }
        Tick { x: 10; y: 10; on: true; visible: tile.selected }
        Item {
            id: foot
            anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
            height: Math.max(52, names.implicitHeight + 16)
            Column {
                id: names
                anchors { left: parent.left; leftMargin: 12; right: more.left; rightMargin: more.visible ? 0 : -36; verticalCenter: parent.verticalCenter }
                spacing: 3
                Txt { width: parent.width; size: 13; text: tile.name; elide: Text.ElideMiddle; maximumLineCount: 1; opacity: tile.hidden ? .7 : 1 }
                Txt {
                    width: parent.width; size: 11; elide: Text.ElideRight; maximumLineCount: 1
                    color: tile.broken ? theme.error : ui.detail
                    text: tile.broken ? qsTr("Broken link") : tile.where || tile.detail
                }
            }
            IconButton {
                id: more
                objectName: "more"
                anchors { right: parent.right; verticalCenter: parent.verticalCenter }
                visible: shell.picking ? shell.canLook(tile) : !selection.active
                glyph: shell.picking ? "eye" : "more"; tint: ui.detail
                text: shell.picking ? qsTr("Look at %1").arg(tile.name) : qsTr("Actions for %1").arg(tile.name)
                onTapped: shell.showEntry(tile)
            }
        }
    }
}
