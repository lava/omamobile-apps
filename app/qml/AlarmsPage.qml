// SPDX-License-Identifier: MIT
import QtQuick
import Omakit

Item {
    id: page
    ListView {
        id: list
        objectName: "alarmList"
        anchors.fill: parent
        boundsBehavior: Flickable.StopAtBounds
        bottomMargin: 96
        // By time of day, as one looks for them.
        model: Array.from(app.state.alarms || []).sort((a, b) => a.time < b.time ? -1 : a.time > b.time ? 1 : a.id.localeCompare(b.id))
        delegate: AlarmRow {}
        header: Column {
            width: list.width
            Note {
                objectName: "ringingNote"
                visible: shell.ringing.length > 0
                height: visible ? implicitHeight || childrenRect.height + 12 : 0
                urgent: true
                title: qsTr("An alarm is ringing"); button: qsTr("Show")
                onTapped: shell.ringHidden = false
            }
            Repeater {
                model: app.connected ? app.state.problems || [] : [qsTr("The alarm service is not running. Nothing will ring.")]
                Note { required property var modelData; objectName: "problemNote"; title: qsTr("Something is wrong"); detail: modelData }
            }
            Repeater {
                model: app.state.missed || []
                Note {
                    required property var modelData
                    objectName: "missedNote"
                    title: (modelData.kind === "timer" ? qsTr("Missed timer") : qsTr("Missed alarm")) + (modelData.label ? ": " + modelData.label : "")
                    detail: modelData.due.text + (modelData.times > 1 ? qsTr(", %1 times").arg(modelData.times) : "") + ". "
                        + (modelData.reason === "not_answered" ? qsTr("It rang, and nobody answered.") : qsTr("The phone was off or asleep, or its clock was changed."))
                    button: qsTr("OK")
                    onTapped: shell.ask({ op: "clear_missed", id: modelData.id })
                }
            }
        }
    }
    Column {
        objectName: "noAlarms"
        visible: app.connected && list.count === 0
        anchors.centerIn: parent
        width: parent.width - 64
        spacing: 12
        Icon { anchors.horizontalCenter: parent.horizontalCenter; name: "alarm"; size: 48; color: ui.detail }
        Txt { width: parent.width; horizontalAlignment: Text.AlignHCenter; text: qsTr("No alarms"); size: 16; color: ui.detail }
    }
}
