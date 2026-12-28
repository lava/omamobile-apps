// SPDX-License-Identifier: MIT
import QtQuick
import Omakit

Sheet {
    id: sheet
    property string fileId
    property string name
    property bool remember: false
    // The core answers {default, apps}; a plain list is fine too.
    readonly property var answer: app.appsFor(fileId)
    readonly property var apps: !answer ? [] : answer.apps !== undefined ? answer.apps : answer.length !== undefined ? answer : []
    readonly property string usual: answer && answer["default"] || ""
    title: qsTr("Open with")
    subtitle: name
    Txt {
        visible: sheet.apps.length === 0
        x: 20; width: parent.width - 40
        bottomPadding: 16
        text: qsTr("No app on this phone can open this kind of file.")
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
            detailText: modelData.id === sheet.usual ? qsTr("Default app") : ""
            onTapped: { shell.closeOverlay(); app.openWith(sheet.fileId, modelData.id, sheet.remember) }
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
