// SPDX-License-Identifier: MIT
// Something that has to be seen: a missed alarm, a problem, or an alarm ringing right now.
import QtQuick
import Omakit

Item {
    id: note
    property string title
    property string detail
    property string button
    property bool urgent: false
    signal tapped
    width: parent ? parent.width : 0
    height: box.height + 12
    Rectangle {
        id: box
        x: 12; y: 6; width: parent.width - 24
        height: Math.max(64, Math.max(words.implicitHeight, act.implicitHeight) + 24)
        color: theme.surface
        radius: ui.radius(width, height)
        border.width: 1; border.color: note.urgent ? theme.accent : theme.error
        Column {
            id: words
            anchors { left: parent.left; leftMargin: 16; right: act.visible ? act.left : parent.right; rightMargin: 12; verticalCenter: parent.verticalCenter }
            spacing: 4
            Txt { width: parent.width; text: note.title; size: 14; font.weight: Font.DemiBold; wrapMode: Text.Wrap }
            Txt { width: parent.width; visible: text !== ""; text: note.detail; size: 12.5; color: ui.detail; wrapMode: Text.WrapAtWordBoundaryOrAnywhere }
        }
        PushButton {
            id: act
            objectName: "noteButton"
            visible: note.button !== ""
            anchors { right: parent.right; rightMargin: 12; verticalCenter: parent.verticalCenter }
            primary: note.urgent
            text: note.button
            onTapped: note.tapped()
        }
    }
}
