// SPDX-License-Identifier: MIT
import QtQuick
import Omakit

Item {
    id: page
    readonly property var timers: Array.from(app.state.timers || [])
    Flickable {
        objectName: "timerList"
        anchors.fill: parent
        visible: page.timers.length > 0
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        contentHeight: rows.implicitHeight + 96
        Column {
            id: rows
            width: parent.width
            Repeater {
                model: page.timers.length
                TimerRow { required property int index; timer: page.timers[index] || ({ id: "", label: "", length_ms: 0, remaining_ms: 0, state: "paused" }) }
            }
        }
    }
    Loader {
        anchors.fill: parent
        active: page.timers.length === 0
        sourceComponent: TimerSetup { onStart: length => shell.startTimer(length) }
    }
}
