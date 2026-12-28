// SPDX-License-Identifier: MIT
// What stands in for photos where there are none.
import QtQuick
import Omakit

Item {
    id: message
    property string glyph
    property string text
    property string more
    Column {
        anchors.centerIn: parent
        width: Math.min(parent.width - 64, 360)
        spacing: 16
        Icon { anchors.horizontalCenter: parent.horizontalCenter; size: 48; name: message.glyph; color: ui.detail; visible: message.height > 200 }
        Txt { objectName: "messageText"; width: parent.width; text: message.text; size: 17; horizontalAlignment: Text.AlignHCenter; wrapMode: Text.Wrap }
        Txt { width: parent.width; visible: text; text: message.more; size: 14; color: ui.detail; horizontalAlignment: Text.AlignHCenter; wrapMode: Text.Wrap; lineHeight: 1.2 }
    }
}
