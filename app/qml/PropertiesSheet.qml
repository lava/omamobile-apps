// SPDX-License-Identifier: MIT
import QtQuick
import Omakit

Sheet {
    id: sheet
    property var ids: []
    property var info: null
    title: qsTr("Properties")
    Component.onCompleted: app.properties(ids)
    Connections {
        target: app
        function onPropertiesChanged(info) { if (info) sheet.info = Object.assign({}, sheet.info, info) }
    }
    readonly property var kinds: ({
        folder: qsTr("Folder"), image: qsTr("Image"), video: qsTr("Video"), audio: qsTr("Audio"), text: qsTr("Text"), code: qsTr("Source code"),
        pdf: qsTr("PDF"), document: qsTr("Document"), archive: qsTr("Archive"), app: qsTr("App"), other: qsTr("File")
    })
    function contains() {
        const i = info
        if (!i || i.files === undefined || (i.kind !== "folder" && !i.folders && ids.length < 2)) return ""
        return qsTr("%1, %2").arg(i.files === 1 ? qsTr("1 file") : qsTr("%1 files").arg(i.files))
                             .arg(i.folders === 1 ? qsTr("1 folder") : qsTr("%1 folders").arg(i.folders || 0))
    }
    readonly property var facts: {
        const i = info || {}, out = []
        const put = (label, value) => { if (value !== undefined && value !== null && value !== "") out.push({ label: label, value: String(value) }) }
        put(qsTr("Name"), i.name)
        put(qsTr("Where"), i.where)
        put(qsTr("Kind"), (kinds[i.kind] || i.kind || "") + (i.mime && i.kind !== "folder" ? " (" + i.mime + ")" : ""))
        put(qsTr("Size"), i.sizeText || (i.bytes !== undefined ? ui.bytes(i.bytes) : ""))
        put(qsTr("Contains"), contains())
        put(qsTr("Points to"), i.link_target)
        put(qsTr("Changed"), i.modified ? ui.date(i.modified) : "")
        put(qsTr("Created"), i.created ? ui.date(i.created) : "")
        put(qsTr("Permissions"), i.mode !== undefined ? ui.mode(i.mode) : "")
        put(qsTr("Owner"), i.owner !== undefined ? i.owner + (i.group ? " (" + i.group + ")" : "") : "")
        return out
    }
    Item { width: 1; height: 24; visible: !sheet.info; Busy { x: 20; width: sheet.width > 520 ? 480 : sheet.width - 40; visible: !sheet.info } }
    Txt { x: 20; width: parent.width - 40; visible: !!sheet.info && !!sheet.info.error; text: visible ? sheet.info.error.message || String(sheet.info.error) : ""; color: theme.error; wrapMode: Text.Wrap }
    Repeater {
        model: sheet.facts
        Column {
            required property var modelData
            objectName: "fact"
            x: 20; width: parent.width - 40
            bottomPadding: 16
            spacing: 4
            Txt { text: modelData.label; size: 12.5; color: ui.detail }
            Txt { width: parent.width; text: modelData.value; wrapMode: Text.WrapAtWordBoundaryOrAnywhere }
        }
    }
}
