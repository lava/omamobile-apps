// SPDX-License-Identifier: MIT
// The window. Everything in it is AppUi, so that the tests can hold AppUi in a window of their own.
import QtQuick
import QtQuick.Window

Window {
    id: window
    width: Math.min(420, Screen.width)
    height: Math.min(880, Screen.height)
    visible: true
    title: qsTr("Gallery")
    color: theme.background

    AppUi {
        anchors.fill: parent
        focus: true
        onLeave: window.close()
    }
}
