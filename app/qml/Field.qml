// SPDX-License-Identifier: MIT
// After SettingsTextField.qml of omamobile-settings (MIT).
import QtQuick
import QtQuick.Templates as T

T.TextField {
    id: control
    property bool bad: false
    property bool bare: false
    implicitWidth: 160
    implicitHeight: Math.max(52, contentHeight + topPadding + bottomPadding)
    leftPadding: bare ? 4 : 14; rightPadding: leftPadding; topPadding: 10; bottomPadding: 10
    font.family: theme.fontFamily
    font.pixelSize: ui.px(16)
    color: theme.foreground
    placeholderTextColor: ui.detail
    selectionColor: theme.accent
    selectedTextColor: theme.onAccent
    selectByMouse: true
    verticalAlignment: TextInput.AlignVCenter
    inputMethodHints: Qt.ImhNoPredictiveText | Qt.ImhNoAutoUppercase
    Txt {
        x: control.leftPadding; y: control.topPadding
        width: control.width - 2 * x; height: control.height - 2 * y
        text: control.placeholderText; font: control.font; color: control.placeholderTextColor
        verticalAlignment: Text.AlignVCenter; elide: Text.ElideRight
        visible: control.length === 0 && control.preeditText.length === 0
    }
    background: Rectangle {
        visible: !control.bare
        radius: ui.radius(width, height)
        color: theme.surface
        border.width: 1
        border.color: control.bad ? theme.error : control.activeFocus ? theme.accent : theme.separator
    }
}
