// SPDX-License-Identifier: MIT
import QtQuick
import Omakit

Sheet {
    id: sheet
    property string fileId
    property bool remember: false
    readonly property var answer: fileId ? app.appsFor(fileId) : ({})
    readonly property var apps: answer.apps || []
    title: qsTr("Open with")
    Txt {
        visible: sheet.apps.length === 0
        x: 20; width: parent.width - 40
        bottomPadding: 16
        text: qsTr("No other app on this phone can open this kind of file.")
        wrapMode: Text.Wrap; color: ui.detail
    }
    Repeater {
        model: sheet.apps
        SheetRow {
            required property var modelData
            objectName: "app"
            text: modelData.name
            glyph: "app"
            pictureSource: modelData.iconSource || ""
            detailText: modelData.id === sheet.answer.default ? qsTr("Default app") : ""
            onTapped: { const id = sheet.fileId, always = sheet.remember; shell.closeOverlay(); app.openWith(id, modelData.id, always) }
        }
    }
    Line { visible: sheet.apps.length > 0 }
    SheetRow {
        objectName: "remember"
        visible: sheet.apps.length > 0
        text: qsTr("Always use the app I choose")
        choice: true; checked: sheet.remember
        onTapped: sheet.remember = !sheet.remember
    }
}
