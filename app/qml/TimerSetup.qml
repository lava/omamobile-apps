// SPDX-License-Identifier: MIT
// A new timer: the wheels, or one tap that sets them to a usual length. Only Start starts it.
import QtQuick
import Omakit

Flickable {
    id: setup
    signal start(string length)
    readonly property var picked: wheels.values
    readonly property bool wide: width > height && width >= 600
    contentHeight: grid.implicitHeight + 32
    boundsBehavior: Flickable.StopAtBounds
    clip: true
    Grid {
        id: grid
        x: 16; y: 8
        width: parent.width - 32
        columns: setup.wide ? 2 : 1
        columnSpacing: 24; rowSpacing: 16
        readonly property real cell: setup.wide ? (width - 24) / 2 : width
        Column {
            width: grid.cell
            spacing: 16
            TimeWheels {
                id: wheels
                objectName: "lengthWheels"
                width: parent.width
                counts: [24, 60, 60]
                units: [qsTr("hours"), qsTr("min"), qsTr("sec")]
                Component.onCompleted: show([0, 5, 0])
            }
            Loader { width: parent.width; active: !setup.wide; visible: active; sourceComponent: startButton }
        }
        Column {
            width: grid.cell
            spacing: 16
            topPadding: setup.wide ? 12 : 0
            Grid {
                id: usual
                width: grid.cell
                columns: 3
                spacing: 8
                Repeater {
                    model: setup.wide ? [1, 3, 5, 10, 15, 30] : [1, 3, 5, 10, 15, 20, 30, 45, 60]
                    PushButton {
                        required property int modelData
                        objectName: "usual-" + modelData
                        width: Math.floor((usual.width - 16) / 3)
                        implicitHeight: 56
                        text: modelData === 60 ? qsTr("1 h") : qsTr("%1 min").arg(modelData)
                        onTapped: wheels.show([Math.floor(modelData / 60), modelData % 60, 0])
                    }
                }
            }
            Loader { width: parent.width; active: setup.wide; visible: active; sourceComponent: startButton }
        }
    }
    Component {
        id: startButton
        PushButton {
            objectName: "startTimer"
            primary: true
            enabled: !wheels.moving && setup.picked.some(v => v > 0)
            text: qsTr("Start")
            onTapped: setup.start(setup.picked[0] + "h" + setup.picked[1] + "m" + setup.picked[2] + "s")
        }
    }
}
