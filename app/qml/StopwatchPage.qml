// SPDX-License-Identifier: MIT
import QtQuick
import Omakit

Item {
    id: page
    property real shown: stopwatch.elapsed()
    readonly property bool wide: width > height && width >= 600
    readonly property var laps: Array.from(stopwatch.laps).map((at, i, all) => ({ nr: i + 1, at: at, took: at - (i ? all[i - 1] : 0) })).reverse()
    Timer { interval: 40; repeat: true; running: stopwatch.running && page.visible; onTriggered: page.shown = stopwatch.elapsed() }
    Connections { target: stopwatch; function onChanged() { page.shown = stopwatch.elapsed() } }
    Item {
        id: main
        width: page.wide ? page.width / 2 : page.width
        height: page.wide ? page.height : Math.max(buttons.height + time.height + 64, page.height * (page.laps.length ? .42 : .7))
        Txt {
            id: time
            objectName: "elapsed"
            anchors.horizontalCenter: parent.horizontalCenter
            y: (parent.height - buttons.height - 24 - height) / 2
            width: parent.width - 32
            horizontalAlignment: Text.AlignHCenter
            text: words.lap(page.shown)
            size: 52; minimumPixelSize: 20; fontSizeMode: Text.HorizontalFit
        }
        Row {
            id: buttons
            anchors { bottom: parent.bottom; bottomMargin: 16; horizontalCenter: parent.horizontalCenter }
            spacing: 12
            readonly property real cell: Math.min(200, (main.width - 44) / 2)
            PushButton {
                objectName: "lapButton"
                width: parent.cell; implicitHeight: 64
                enabled: stopwatch.running || page.shown > 0
                text: stopwatch.running ? qsTr("Lap") : qsTr("Reset")
                onTapped: stopwatch.running ? stopwatch.lap() : stopwatch.reset()
            }
            PushButton {
                objectName: "runButton"
                width: parent.cell; implicitHeight: 64
                primary: true
                text: stopwatch.running ? qsTr("Stop") : page.shown > 0 ? qsTr("Go on") : qsTr("Start")
                onTapped: stopwatch.running ? stopwatch.stop() : stopwatch.start()
            }
        }
    }
    ListView {
        objectName: "lapList"
        anchors { left: page.wide ? main.right : parent.left; right: parent.right; top: page.wide ? parent.top : main.bottom; bottom: parent.bottom }
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        bottomMargin: 16
        model: page.laps
        delegate: Item {
            id: lap
            required property var modelData
            width: ListView.view.width; height: Math.max(52, ui.px(15) + 32)
            Txt { x: 20; anchors.verticalCenter: parent.verticalCenter; text: qsTr("Lap %1").arg(lap.modelData.nr); color: ui.detail; size: 14 }
            Txt { anchors { right: total.left; rightMargin: 20; verticalCenter: parent.verticalCenter } text: words.lap(lap.modelData.took); size: 15 }
            Txt { id: total; anchors { right: parent.right; rightMargin: 20; verticalCenter: parent.verticalCenter } text: words.lap(lap.modelData.at); color: ui.detail; size: 14 }
            Line { anchors.bottom: parent.bottom; x: 20; width: parent.width - 40 }
        }
    }
}
