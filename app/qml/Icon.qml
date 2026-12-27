// SPDX-License-Identifier: MIT
import QtQuick

Image {
    property string name
    property color color: theme.foreground
    property int size: 24
    width: size; height: size
    source: name ? ui.iconUrl(name, color) : ""
    sourceSize: Qt.size(size * ui.dpr, size * ui.dpr)
    asynchronous: true
    Accessible.ignored: true
}
