// SPDX-License-Identifier: MIT
// The way here from the nearest place. Scrolls sideways, and always comes to rest on the current folder.
import QtQuick
import Omakit

Flickable {
    id: bar
    height: 48
    contentWidth: crumbs.width
    clip: true
    flickableDirection: Flickable.HorizontalFlick
    boundsBehavior: Flickable.StopAtBounds
    function toEnd() { contentX = Math.max(0, contentWidth - width) }
    onContentWidthChanged: Qt.callLater(toEnd)
    onWidthChanged: Qt.callLater(toEnd)
    Row {
        id: crumbs
        leftPadding: 8; rightPadding: 16
        Repeater {
            model: app.crumbs || []
            Row {
                id: step
                required property var modelData
                required property int index
                readonly property bool here: index === app.crumbs.length - 1
                Icon { visible: step.index > 0; name: "chevron"; size: 16; color: ui.detail; anchors.verticalCenter: parent.verticalCenter }
                Press {
                    objectName: "crumb"
                    implicitWidth: Math.max(48, Math.min(word.implicitWidth, 220) + 16)
                    text: step.modelData.label
                    background: Rectangle { color: parent.lit ? theme.pressed : "transparent"; radius: ui.radius(width, height) }
                    contentItem: Item {
                        Txt {
                            id: word
                            anchors.centerIn: parent
                            width: Math.min(implicitWidth, 220)
                            text: step.modelData.label; size: 14; elide: Text.ElideMiddle
                            color: step.here ? theme.accent : ui.detail
                        }
                    }
                    onTapped: if (!step.here) shell.go(step.modelData.id)
                }
            }
        }
    }
}
