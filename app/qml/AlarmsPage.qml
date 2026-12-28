// SPDX-License-Identifier: MIT
import QtQuick
import Omakit

Item {
    id: page
    // By time of day, as one looks for them.
    readonly property var alarms: Array.from(app.state.alarms || []).sort((a, b) => a.time < b.time ? -1 : a.time > b.time ? 1 : a.id.localeCompare(b.id))
    // Not a ListView: every news brings a new array, which would throw that back to its start.
    Flickable {
        id: list
        objectName: "alarmList"
        anchors.fill: parent
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        contentHeight: rows.implicitHeight + 96
        Column {
            id: rows
            width: list.width
            Note {
                objectName: "ringingNote"
                visible: shell.ringing.length > 0
                urgent: true
                title: qsTr("An alarm is ringing"); button: qsTr("Show")
                onTapped: shell.ringHidden = false
            }
            Repeater {
                model: app.connected ? app.state.problems || [] : [qsTr("The alarm service is not running. Nothing will ring.")]
                Note { required property var modelData; objectName: "problemNote"; title: qsTr("Something is wrong"); detail: modelData }
            }
            Repeater {
                model: shell.snoozed
                Note {
                    required property var modelData
                    objectName: "snoozedNote"
                    urgent: true
                    title: qsTr("Snoozed") + (modelData.label ? ": " + modelData.label : "")
                    detail: modelData.until ? qsTr("Rings again in %1").arg(words.until(modelData.until.unix_ms - shell.now)) : ""
                    button: qsTr("End")
                    onTapped: shell.ask({ op: "dismiss", id: modelData.id })
                }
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
            Repeater {
                model: page.alarms.length
                AlarmRow { required property int index; alarm: page.alarms[index] || ({ id: "", time: "", days: [], label: "" }) }
            }
        }
    }
    Column {
        objectName: "noAlarms"
        visible: app.connected && page.alarms.length === 0
        anchors.centerIn: parent
        width: parent.width - 64
        spacing: 12
        Icon { anchors.horizontalCenter: parent.horizontalCenter; name: "alarm"; size: 48; color: ui.detail }
        Txt { width: parent.width; horizontalAlignment: Text.AlignHCenter; text: qsTr("No alarms"); size: 16; color: ui.detail }
    }
}
