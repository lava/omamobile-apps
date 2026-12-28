// SPDX-License-Identifier: MIT
import QtQuick
import Omakit

Rectangle {
    id: bar
    readonly property var held: app.clipboard
    readonly property string words: !held ? "" : held.move ? qsTr("%1 to move").arg(ui.items(held.count)) : qsTr("%1 to copy").arg(ui.items(held.count))
    // "Cancel" becomes a cross where three pieces of text do not fit.
    readonly property bool roomy: width >= 32 + ui.px(15) * 6 + 24 + cancel.implicitWidth + paste.implicitWidth
    height: Math.max(48, paste.implicitHeight) + 24
    color: theme.raised
    Line {}
    Column {
        anchors { left: parent.left; leftMargin: 16; right: buttons.left; rightMargin: 12; verticalCenter: parent.verticalCenter }
        spacing: 2
        Txt { objectName: "pasteCount"; width: parent.width; text: !bar.held ? "" : bar.roomy ? ui.items(bar.held.count) : bar.held.count; elide: Text.ElideRight; Accessible.name: bar.words }
        Txt { width: parent.width; text: bar.held && bar.held.move ? qsTr("to move") : qsTr("to copy"); size: 12.5; color: ui.detail; elide: Text.ElideRight }
    }
    Row {
        id: buttons
        anchors { right: parent.right; rightMargin: 16; verticalCenter: parent.verticalCenter }
        spacing: 8
        PushButton { id: cancel; objectName: "pasteCancel"; visible: bar.roomy; quiet: true; text: qsTr("Cancel"); onTapped: app.clearClipboard() }
        IconButton { objectName: "pasteCancelIcon"; visible: !bar.roomy; glyph: "close"; text: qsTr("Cancel"); onTapped: app.clearClipboard() }
        PushButton { id: paste; objectName: "paste"; primary: true; enabled: !app.inTrash && !app.searching && !app.job; text: qsTr("Paste here"); onTapped: app.paste() }
    }
}
