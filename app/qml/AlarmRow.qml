// SPDX-License-Identifier: MIT
// One alarm: a tap opens it, the switch turns it on and off.
import QtQuick
import Omakit

Item {
    id: row
    required property var modelData
    readonly property var alarm: modelData
    readonly property bool on: alarm.enabled
    readonly property string when: {
        if (alarm.state === "ringing") return qsTr("Ringing now")
        if (alarm.state === "snoozed") return qsTr("Snoozed")
        if (!alarm.next) return ""
        return (alarm.skipped ? qsTr("Next time skipped, rings in %1") : qsTr("Rings in %1")).arg(words.until(alarm.next.unix_ms - shell.now))
    }
    objectName: "alarmRow"
    width: ListView.view ? ListView.view.width : 0
    height: Math.max(88, column.implicitHeight + 28)
    Press {
        id: open
        objectName: "openAlarm"
        anchors.fill: parent
        text: row.alarm.time + " " + row.alarm.label
        onTapped: shell.editAlarm(row.alarm)
        background: Rectangle { color: open.lit ? theme.pressed : "transparent"; border.width: open.visualFocus ? 1 : 0; border.color: theme.accent }
    }
    Column {
        id: column
        anchors { left: parent.left; leftMargin: 20; right: toggle.left; rightMargin: 8; verticalCenter: parent.verticalCenter }
        spacing: 3
        Txt { text: row.alarm.time; size: 34; color: row.on ? theme.foreground : ui.detail }
        Txt {
            width: parent.width
            text: words.days(row.alarm) + (row.alarm.label ? " · " + row.alarm.label : "")
            size: 14; color: row.on ? theme.foreground : ui.detail; elide: Text.ElideRight
        }
        Txt { objectName: "when"; width: parent.width; visible: text !== ""; text: row.when; size: 12.5; color: ui.detail; elide: Text.ElideRight }
        Txt { width: parent.width; visible: text !== ""; text: row.alarm.note || ""; size: 12.5; color: ui.detail; wrapMode: Text.Wrap }
    }
    Toggle {
        id: toggle
        objectName: "alarmSwitch"
        anchors { right: parent.right; rightMargin: 10; verticalCenter: parent.verticalCenter }
        on: row.on
        text: qsTr("Alarm at %1").arg(row.alarm.time)
        onTapped: shell.ask({ op: row.on ? "disable" : "enable", id: row.alarm.id })
    }
    Line { anchors.bottom: parent.bottom; x: 20; width: parent.width - 40 }
}
