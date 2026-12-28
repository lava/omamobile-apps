// SPDX-License-Identifier: MIT
import QtQuick
import Omakit

Sheet {
    id: sheet
    property string fileId
    property var info: null
    title: qsTr("Details")
    Component.onCompleted: app.details(fileId)
    Connections { target: app; function onDetailsReady(info) { if (info.id === sheet.fileId) sheet.info = info } }
    readonly property var facts: {
        const i = info
        if (!i) return []
        const pixels = i.width ? qsTr("%1 x %2").arg(i.width).arg(i.height) + (i.width * i.height >= 1e6 ? qsTr(" (%1 megapixels)").arg((i.width * i.height / 1e6).toFixed(1)) : "") : ""
        return [
            { label: i.dated ? qsTr("Taken") : qsTr("Changed"), value: i.taken },
            { label: qsTr("Name"), value: i.name },
            { label: qsTr("Folder"), value: i.where },
            { label: qsTr("Resolution"), value: pixels },
            { label: qsTr("Size"), value: ui.bytes(i.bytes) + (i.format ? ", " + i.format : "") }
        ].filter(f => f.value)
    }
    Repeater {
        model: sheet.facts
        Column {
            required property var modelData
            objectName: "fact"
            x: 20; width: parent.width - 40
            bottomPadding: 16
            spacing: 4
            Txt { text: modelData.label; size: 12.5; color: ui.detail }
            Txt { objectName: "factValue"; width: parent.width; text: modelData.value; wrapMode: Text.WrapAtWordBoundaryOrAnywhere }
        }
    }
}
