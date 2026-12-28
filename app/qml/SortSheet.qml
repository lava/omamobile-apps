// SPDX-License-Identifier: MIT
import QtQuick
import Omakit

ActionSheet {
    readonly property var prefs: app.prefs || ({})
    title: qsTr("Sort by")
    actions: [
        { key: "name", label: qsTr("Name"), on: prefs.sort === "name", round: true },
        { key: "size", label: qsTr("Size"), on: prefs.sort === "size", round: true },
        { key: "date", label: qsTr("Date changed"), on: prefs.sort === "date", round: true },
        { key: "type", label: qsTr("Type"), on: prefs.sort === "type", round: true },
        { key: "descending", label: qsTr("Reverse order"), on: prefs.ascending === false, line: true },
        { key: "folders", label: qsTr("Folders first"), on: !!prefs.folders_first }
    ]
    onChosen: key => {
        if (key === "descending") app.setPref("ascending", prefs.ascending === false)
        else if (key === "folders") app.setPref("folders_first", !prefs.folders_first)
        else app.setPref("sort", key)
    }
}
