// SPDX-License-Identifier: MIT
import QtQuick
import Omakit

Dialog {
    id: dialog
    property string original
    signal given(string text)
    function finish() { Qt.inputMethod.commit(); const text = field.text; shell.closeOverlay(); given(text) }
    title: qsTr("Label")
    Field {
        id: field
        objectName: "labelField"
        width: parent.width
        text: dialog.original
        maximumLength: 200
        placeholderText: qsTr("What is it for?")
        onAccepted: dialog.finish()
    }
    Pair { width: parent.width; acceptText: qsTr("OK"); onCancelled: shell.closeOverlay(); onAccepted: dialog.finish() }
    Component.onCompleted: { field.forceActiveFocus(); field.selectAll(); Qt.inputMethod.show() }
}
