// SPDX-License-Identifier: MIT
// A short message for a while, with Undo where that is possible.
import QtQuick

Rectangle {
    id: toast
    property string text
    property bool canUndo: false
    signal undoTapped
    function show(words, undo) { text = words; canUndo = undo; visible = true; life.interval = undo ? 8000 : 4000; life.restart() }
    function hide() { visible = false; life.stop() }
    visible: false
    height: Math.max(56, message.implicitHeight + 28)
    radius: ui.radius(width, height)
    color: theme.background
    Rectangle { anchors.fill: parent; radius: parent.radius; color: theme.raised; border.width: 1; border.color: ui.detail }
    MouseArea { anchors.fill: parent; onClicked: toast.hide() }
    Txt {
        id: message
        objectName: "toastText"
        anchors { left: parent.left; leftMargin: 16; right: undo.visible ? undo.left : parent.right; rightMargin: undo.visible ? 4 : 16; verticalCenter: parent.verticalCenter }
        text: toast.text; size: 14; wrapMode: Text.Wrap; maximumLineCount: 4; elide: Text.ElideRight
        Accessible.role: Accessible.AlertMessage
    }
    PushButton {
        id: undo
        objectName: "undo"
        anchors { right: parent.right; rightMargin: 4; verticalCenter: parent.verticalCenter }
        visible: toast.canUndo
        implicitWidth: Math.max(72, ui.px(15) * 3)
        quiet: true
        text: qsTr("Undo")
        onTapped: { toast.hide(); toast.undoTapped() }
    }
    Timer { id: life; onTriggered: toast.hide() }
}
