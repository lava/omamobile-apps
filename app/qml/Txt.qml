// SPDX-License-Identifier: MIT
import QtQuick

Text {
    property real size: 15
    font.family: theme.fontFamily
    font.pixelSize: ui.px(size)
    color: theme.foreground
    textFormat: Text.PlainText
}
