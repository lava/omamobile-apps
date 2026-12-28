// SPDX-License-Identifier: MIT
import QtQuick

Dialog {
    id: dialog
    property string message
    property string acceptText
    property bool danger: true
    property var action
    Txt { objectName: "confirmText"; width: parent.width; text: dialog.message; wrapMode: Text.WrapAtWordBoundaryOrAnywhere; color: ui.detail; lineHeight: 1.2 }
    Pair {
        width: parent.width
        acceptText: dialog.acceptText
        danger: dialog.danger
        onCancelled: shell.closeOverlay()
        onAccepted: { const run = dialog.action; shell.closeOverlay(); run() }
    }
}
