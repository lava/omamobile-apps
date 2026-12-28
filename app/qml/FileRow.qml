// SPDX-License-Identifier: MIT
import QtQuick
import Omakit

Item {
    id: row
    objectName: "fileRow"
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
    width: ListView.view ? ListView.view.width : 0
    height: ui.rowHeight
    opacity: shell.dimmed(row) ? .4 : 1
    ListView.onPooled: touch.reset()

    Rectangle {
        anchors.fill: parent
        color: touch.lit ? theme.pressed : theme.selection
        visible: touch.lit || row.selected || shell.markedIds.includes(row.fileId)
    }
    Rectangle { width: 4; height: parent.height; color: theme.accent; visible: shell.revealedId === row.fileId || shell.markedIds.includes(row.fileId) }
    FileTouch { id: touch; objectName: "touch"; anchors.fill: parent; entry: row }
    FilePicture {
        id: picture
        x: 16; width: 44; height: 44
        anchors.verticalCenter: parent.verticalCenter
        entry: row
        visible: !row.selected
    }
    Tick { anchors.centerIn: picture; width: 28; height: 28; on: true; visible: row.selected }
    Column {
        anchors { left: picture.right; leftMargin: 16; right: more.left; rightMargin: more.visible ? 4 : -32; verticalCenter: parent.verticalCenter }
        spacing: 5
        Txt { width: parent.width; text: row.name; elide: Text.ElideMiddle; opacity: row.hidden ? .7 : 1; maximumLineCount: 1 }
        Txt {
            width: parent.width; size: 12.5; elide: Text.ElideRight; maximumLineCount: 1
            color: row.broken ? theme.error : ui.detail
            text: row.broken ? qsTr("Broken link") : row.where ? qsTr("in %1").arg(row.where) : row.detail
        }
    }
    IconButton {
        id: more
        objectName: "more"
        anchors { right: parent.right; rightMargin: 6; verticalCenter: parent.verticalCenter }
        visible: shell.picking ? shell.canLook(row) : !selection.active
        glyph: shell.picking ? "eye" : "more"; tint: ui.detail
        text: shell.picking ? qsTr("Look at %1").arg(row.name) : qsTr("Actions for %1").arg(row.name)
        onTapped: shell.showEntry(row)
    }
}
