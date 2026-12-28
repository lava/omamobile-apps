// SPDX-License-Identifier: MIT
import QtQuick
import Omakit

Dialog {
    id: dialog
    property string purpose          // "mkdir", "mkfile" or "rename"
    property string fileId
    property string original
    property bool isDir: false
    readonly property string typed: field.text
    readonly property bool same: purpose === "rename" && typed === original
    property string problem
    // Reads the field itself: `typed` may still hold the text before this change.
    function check() { const name = field.text; problem = name === "" || (purpose === "rename" && name === original) ? "" : app.checkName(name) || "" }
    function finish() {
        Qt.inputMethod.commit()
        check()
        if (typed === "" || same || problem || !armed) return
        const name = typed, why = purpose, id = fileId
        shell.closeOverlay()
        if (why === "rename") { app.rename(id, name); selection.clear() }
        else if (why === "mkdir") app.mkdir(name)
        else app.mkfile(name)
    }
    title: purpose === "rename" ? qsTr("Rename") : purpose === "mkdir" ? qsTr("New folder") : qsTr("New file")
    Column {
        width: parent.width
        spacing: 8
        Field {
            id: field
            objectName: "nameField"
            width: parent.width
            bad: dialog.problem !== ""
            placeholderText: qsTr("Name")
            text: dialog.original
            onTextChanged: dialog.check()
            onAccepted: dialog.finish()
        }
        // Holds its line while empty, so the buttons do not jump as one types.
        Txt {
            objectName: "nameProblem"
            width: parent.width
            text: dialog.problem || " "
            size: 13; color: theme.error; wrapMode: Text.Wrap
        }
    }
    Pair {
        width: parent.width
        acceptText: dialog.purpose === "rename" ? qsTr("Rename") : qsTr("Create")
        acceptEnabled: dialog.typed !== "" && !dialog.same && dialog.problem === ""
        onCancelled: shell.closeOverlay()
        onAccepted: dialog.finish()
    }
    Component.onCompleted: {
        field.forceActiveFocus()
        const dot = original.lastIndexOf(".")
        if (purpose === "rename" && !isDir && dot > 0) field.select(0, dot)
        else field.selectAll()
        Qt.inputMethod.show()
    }
}
