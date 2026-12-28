// SPDX-License-Identifier: MIT
// A thin bar: filled to `fraction`, or running along when that is not known (below 0).
import QtQuick

Rectangle {
    id: bar
    property real fraction: -1
    height: 3
    color: theme.separator
    clip: true
    Rectangle {
        id: fill
        height: parent.height
        width: bar.fraction < 0 ? parent.width / 4 : parent.width * Math.min(1, bar.fraction)
        x: bar.fraction < 0 ? run.at * bar.width : 0
        color: theme.accent
    }
    NumberAnimation {
        id: run
        property real at: 0
        target: run; property: "at"
        from: -.25; to: 1; duration: 1100
        loops: Animation.Infinite
        running: bar.visible && bar.fraction < 0
    }
}
