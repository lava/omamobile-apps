// SPDX-License-Identifier: MIT
import QtQuick
import Omakit

Item {
    id: row
    required property var modelData
    readonly property var timer: modelData
    readonly property bool paused: timer.state === "paused"
    readonly property real left: paused ? timer.remaining_ms : Math.max(0, timer.next.unix_ms - shell.now)
    objectName: "timerRow"
    width: ListView.view ? ListView.view.width : 0
    height: column.implicitHeight + 32
    Column {
        id: column
        x: 20; y: 16; width: parent.width - 40
        spacing: 8
        Txt { width: parent.width; text: (row.timer.label ? row.timer.label + " · " : "") + words.length(row.timer.length_ms) + (row.paused ? " · " + qsTr("held") : ""); size: 14; color: ui.detail; elide: Text.ElideRight }
        Txt { objectName: "timeLeft"; text: words.countdown(row.left); size: 44; color: row.paused ? ui.detail : theme.foreground }
        Busy { width: parent.width; fraction: row.timer.length_ms > 0 ? 1 - row.left / row.timer.length_ms : 0 }
        Item { width: 1; height: 4 }
        Row {
            spacing: 8
            readonly property real cell: (column.width - 16) / 3
            PushButton { objectName: "holdTimer"; width: parent.cell; primary: row.paused; text: row.paused ? qsTr("Go on") : qsTr("Hold"); onTapped: shell.ask({ op: row.paused ? "resume" : "pause", id: row.timer.id }) }
            PushButton { objectName: "moreTimer"; width: parent.cell; text: qsTr("+1 min"); onTapped: shell.ask({ op: "extend", id: row.timer.id, length: "1m" }) }
            PushButton { objectName: "endTimer"; width: parent.cell; text: qsTr("End"); onTapped: shell.ask({ op: "remove", id: row.timer.id }) }
        }
    }
    Line { anchors.bottom: parent.bottom }
}
