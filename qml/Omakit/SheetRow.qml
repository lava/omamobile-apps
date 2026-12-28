// SPDX-License-Identifier: MIT
// One line of a sheet or the drawer: icon, words, and a tick where it is a choice.
import QtQuick

Press {
    id: control
    property string glyph
    property string detailText
    property string pictureSource
    property bool danger: false
    property bool current: false
    property bool choice: false
    property bool roundTick: false
    readonly property color ink: danger ? theme.error : current ? theme.accent : theme.foreground
    implicitHeight: Math.max(56, words.implicitHeight + 24)
    width: parent ? parent.width : implicitWidth
    opacity: enabled ? 1 : .45
    background: Rectangle {
        color: control.lit ? theme.pressed : control.current ? theme.selection : "transparent"
        border.width: control.visualFocus ? 1 : 0
        border.color: theme.accent
    }
    contentItem: Item {
        Icon {
            id: picture
            x: 20
            anchors.verticalCenter: parent.verticalCenter
            visible: control.glyph || control.pictureSource
            name: control.glyph; color: control.ink
            source: control.pictureSource ? control.pictureSource : name ? ui.iconUrl(name, color) : ""
        }
        Column {
            id: words
            anchors { left: parent.left; leftMargin: picture.visible ? 64 : 20; right: parent.right; rightMargin: control.choice ? 60 : 20; verticalCenter: parent.verticalCenter }
            spacing: 3
            Txt { width: parent.width; text: control.text; color: control.ink; wrapMode: Text.Wrap; maximumLineCount: 2; elide: Text.ElideRight }
            Txt { width: parent.width; visible: text; text: control.detailText; size: 12.5; color: ui.detail; elide: Text.ElideRight }
        }
        Tick {
            visible: control.choice
            anchors { right: parent.right; rightMargin: 20; verticalCenter: parent.verticalCenter }
            on: control.checked; round: control.roundTick
        }
    }
}
