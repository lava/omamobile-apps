// SPDX-License-Identifier: MIT
import QtQuick
import QtQuick.Window

Window {
    id: window
    width: Math.min(420, Screen.width)
    height: Math.min(880, Screen.height)
    visible: true
    title: qsTr("Clock")
    color: theme.background
    AppUi {
        id: shell
        anchors.fill: parent
        focus: true
        onLeave: window.close()
        Component.onCompleted: onlyForRing = app.startedFor === "ringing"
        // Asked for again while open: "ringing" brings the ringing screen back, anything else the alarms.
        Connections {
            target: app
            function onAsked(what) { if (what === "ringing") shell.ringHidden = false; else if (what === "alarms") shell.tab = 0 }
        }
    }
}
