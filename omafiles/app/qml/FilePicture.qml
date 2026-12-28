// SPDX-License-Identifier: MIT
// The icon of a file, or its thumbnail once that is there.
import QtQuick
import Omakit

Item {
    id: picture
    required property Item entry
    property int iconSize: 32
    property int thumbSize: 144
    opacity: entry.hidden ? .6 : 1
    Image {
        anchors.centerIn: parent
        width: picture.iconSize; height: picture.iconSize
        sourceSize: Qt.size(picture.iconSize * ui.dpr, picture.iconSize * ui.dpr)
        source: picture.entry.iconSource
        asynchronous: true
        visible: thumb.status !== Image.Ready
    }
    Image {
        id: thumb
        anchors.fill: parent
        sourceSize: Qt.size(picture.thumbSize, picture.thumbSize)
        source: picture.entry.thumbSource
        fillMode: Image.PreserveAspectCrop
        clip: true
        asynchronous: true
        visible: status === Image.Ready
    }
    Rectangle {
        visible: picture.entry.isLink
        anchors { right: parent.right; bottom: parent.bottom }
        width: 18; height: 18
        color: theme.background
        Icon { anchors.centerIn: parent; size: 14; name: picture.entry.isLink ? (picture.entry.broken ? "alert" : "link") : ""; color: picture.entry.broken ? theme.error : ui.detail }
    }
}
