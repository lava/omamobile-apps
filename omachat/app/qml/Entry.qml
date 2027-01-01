// SPDX-License-Identifier: MIT
// One thing in the conversation: what the user or the model said, what a tool did, or a note about it.
import QtQuick
import Omakit

Item {
    id: entry
    required property string kind // user, model, tool, bad, stats
    required property string head
    required property string body
    readonly property bool card: kind === "user" || kind === "tool"
    width: ListView.view ? ListView.view.width : 0
    height: box.height + (kind === "stats" ? 14 : 10)

    Rectangle {
        id: box
        objectName: "entry-" + entry.kind
        readonly property int pad: entry.card ? 12 : 0
        width: entry.kind === "user" ? Math.min(entry.width * .85, Math.max(body.implicitWidth, head.implicitWidth) + 2 * pad) : entry.width
        height: words.height + 2 * pad
        anchors.right: entry.kind === "user" ? parent.right : undefined
        radius: ui.radius(width, height)
        color: entry.kind === "user" ? theme.selection : entry.kind === "tool" ? theme.surface : "transparent"
        border.width: entry.kind === "tool" ? 1 : 0
        border.color: theme.separator
        Column {
            id: words
            x: box.pad; y: box.pad
            width: box.width - 2 * box.pad
            spacing: 4
            Txt { id: head; visible: text; width: parent.width; text: entry.head; size: 13; font.weight: Font.DemiBold; color: theme.accent; elide: Text.ElideRight }
            TextEdit {
                id: body
                visible: text
                width: parent.width
                text: entry.body
                readOnly: true; selectByMouse: false; activeFocusOnPress: false
                textFormat: TextEdit.PlainText
                wrapMode: TextEdit.Wrap
                font.family: theme.fontFamily
                font.pixelSize: ui.px(entry.kind === "stats" ? 11.5 : entry.kind === "tool" ? 13.5 : 15)
                color: entry.kind === "bad" ? theme.error : entry.kind === "stats" ? ui.detail : theme.foreground
            }
        }
    }
}
