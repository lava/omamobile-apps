// SPDX-License-Identifier: MIT
import QtQuick
import Omakit

Item {
    id: page
    readonly property var timers: Array.from(app.state.timers || [])
    ListView {
        objectName: "timerList"
        anchors.fill: parent
        visible: page.timers.length > 0
        boundsBehavior: Flickable.StopAtBounds
        bottomMargin: 96
        model: page.timers
        delegate: TimerRow {}
    }
    Loader {
        anchors.fill: parent
        active: page.timers.length === 0
        sourceComponent: TimerSetup { onStart: length => shell.startTimer(length) }
    }
}
