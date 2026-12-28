// SPDX-License-Identifier: MIT
// A name is taken where files are being put. The job waits until this is answered.
import QtQuick
import Omakit

Dialog {
    id: dialog
    readonly property var ask: app.ask
    readonly property bool folders: !!ask && !!ask.src && !!ask.dst && ask.src.is_dir && ask.dst.is_dir
    property bool all: false
    // The next question may come at once: start afresh, and let no second tap answer it.
    onAskChanged: { all = false; rearm() }
    closable: false
    function facts(side) {
        if (!side) return ""
        const parts = side.is_dir ? [qsTr("folder")] : [ui.bytes(side.size || 0)]
        if (side.modified) parts.push(ui.date(side.modified))
        return parts.join(", ")
    }
    title: folders ? qsTr("This folder is already here") : qsTr("This name is taken")
    Txt { objectName: "askName"; width: parent.width; text: dialog.ask ? dialog.ask.name : ""; wrapMode: Text.WrapAtWordBoundaryOrAnywhere; maximumLineCount: 4; elide: Text.ElideRight }
    Column {
        width: parent.width
        spacing: 10
        Repeater {
            model: dialog.ask ? [[qsTr("Already here"), dialog.ask.dst], [qsTr("New"), dialog.ask.src]] : []
            Column {
                required property var modelData
                width: parent.width; spacing: 2
                Txt { text: modelData[0]; size: 12.5; color: ui.detail }
                Txt { width: parent.width; text: dialog.facts(modelData[1]); size: 13.5; wrapMode: Text.Wrap }
            }
        }
    }
    SheetRow {
        objectName: "askAll"
        x: -20; width: parent.width + 40
        text: qsTr("Do this for all")
        choice: true; checked: dialog.all
        onTapped: dialog.all = !dialog.all
    }
    Column {
        width: parent.width
        spacing: 8
        PushButton { objectName: "askMerge"; width: parent.width; visible: dialog.folders; primary: true; text: qsTr("Merge"); onTapped: shell.answer("merge", dialog.all) }
        PushButton { objectName: "askKeep"; width: parent.width; primary: !dialog.folders; text: qsTr("Keep both"); onTapped: shell.answer("keep_both", dialog.all) }
        PushButton { objectName: "askSkip"; width: parent.width; text: qsTr("Skip"); onTapped: shell.answer("skip", dialog.all) }
        PushButton { objectName: "askReplace"; width: parent.width; danger: true; text: dialog.folders ? qsTr("Replace the whole folder") : qsTr("Replace"); onTapped: shell.answer("replace", dialog.all) }
        PushButton { objectName: "askCancel"; width: parent.width; quiet: true; text: qsTr("Stop"); onTapped: shell.answer("cancel", false) }
    }
}
