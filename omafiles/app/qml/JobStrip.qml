// SPDX-License-Identifier: MIT
import QtQuick
import Omakit

Rectangle {
    id: strip
    readonly property var job: app.job
    height: Math.max(56, words.implicitHeight + 24)
    color: theme.raised
    Busy { width: parent.width; visible: strip.visible; fraction: strip.job && strip.job.fraction !== undefined ? strip.job.fraction : -1 }
    Column {
        id: words
        anchors { left: parent.left; leftMargin: 16; right: percent.left; rightMargin: 8; verticalCenter: parent.verticalCenter }
        spacing: 3
        Txt { objectName: "jobLabel"; width: parent.width; text: strip.job ? strip.job.label || "" : ""; elide: Text.ElideRight }
        Txt { width: parent.width; visible: text; text: strip.job ? strip.job.name || "" : ""; size: 12.5; color: ui.detail; elide: Text.ElideMiddle }
    }
    Txt {
        id: percent
        anchors { right: parent.right; rightMargin: stop.visible ? 60 : 16; verticalCenter: parent.verticalCenter }
        text: strip.job && strip.job.fraction >= 0 ? Math.floor(strip.job.fraction * 100) + "%" : ""
        size: 13; color: ui.detail
    }
    IconButton {
        id: stop
        objectName: "jobCancel"
        anchors { right: parent.right; rightMargin: 6; verticalCenter: parent.verticalCenter }
        visible: !!strip.job && strip.job.cancellable !== false
        glyph: "close"; text: qsTr("Stop")
        onTapped: app.cancelJob()
    }
}
