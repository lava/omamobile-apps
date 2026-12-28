// SPDX-License-Identifier: MIT
// The folders that have pictures in them.
import QtQuick
import Omakit

Item {
    function toTop() { tiles.cancelFlick(); tiles.positionViewAtBeginning() }
    GridView {
        id: tiles
        objectName: "albumTiles"
        readonly property int across: Math.max(2, Math.floor((width - 20) / Math.max(156, 140 * theme.fontScale)))
        x: 10; width: parent.width - 20; height: parent.height
        model: app.albums
        clip: true
        topMargin: 8; bottomMargin: 24
        boundsBehavior: Flickable.StopAtBounds
        maximumFlickVelocity: 7000
        currentIndex: -1
        keyNavigationEnabled: false
        cellWidth: Math.floor(width / across)
        cellHeight: cellWidth + Math.max(48, Math.ceil(ui.px(14) * 1.4 + ui.px(12) * 1.4) + 12)
        delegate: Item {
            id: place
            required property var modelData
            width: tiles.cellWidth; height: tiles.cellHeight
            Press {
                id: tile
                objectName: "albumTile"
                anchors { fill: parent; margins: 6 }
                text: qsTr("%1, %2").arg(place.modelData.label).arg(shell.count(place.modelData.count))
                background: Rectangle { color: tile.lit ? theme.pressed : "transparent" }
                contentItem: Item {
                    Tile { id: cover; width: parent.width; height: width; fileId: place.modelData.cover; version: place.modelData.version; video: place.modelData.video; Accessible.ignored: true }
                    Txt { id: name; objectName: "albumLabel"; x: 4; width: parent.width - 8; anchors { top: cover.bottom; topMargin: 8 } text: place.modelData.label; size: 14; font.weight: Font.DemiBold; elide: Text.ElideMiddle }
                    Txt { x: 4; width: parent.width - 8; anchors { top: name.bottom; topMargin: 2 } text: shell.count(place.modelData.count); size: 12; color: ui.detail; elide: Text.ElideRight }
                }
                onTapped: shell.openAlbum(place.modelData.id)
            }
        }
    }
    Message {
        anchors.fill: parent
        visible: app.complete && app.albums.length === 0
        glyph: "folder"; text: qsTr("No albums yet")
        more: qsTr("Every folder with photos in it is an album.")
    }
}
