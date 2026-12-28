// SPDX-License-Identifier: MIT
// The window of a file dialog.
import QtQuick
import QtQuick.Window

Window {
    width: Math.min(420, Screen.width)
    height: Math.min(880, Screen.height)
    visible: true
    title: picker.title || app.title
    color: theme.background

    PickerUi { anchors.fill: parent; focus: true }
}
