// SPDX-License-Identifier: MIT
import QtQuick
import Omakit

FocusScope {
    id: shell                             // the kit looks for this id
    signal leave
    property alias iconUrl: ui.iconUrl    // for tests
    property Component overlay: null
    function closeOverlay() { overlay = null }
    function back() { if (overlay) closeOverlay(); else leave() }

    Ui { id: ui }                         // and for this one
    Shortcut { sequences: ["Escape", "Back"]; autoRepeat: false; onActivated: shell.back() }

    Rectangle { anchors.fill: parent; color: theme.background }
    IconButton {
        objectName: "menuButton"
        anchors { right: parent.right; rightMargin: 6 }
        glyph: "more"; text: qsTr("More")
        onTapped: shell.overlay = menu
    }
    Txt { objectName: "title"; anchors.centerIn: parent; text: qsTr("Hello"); size: 18 }
    Toast {
        id: toast
        objectName: "toast"
        anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: 16 }
        width: Math.min(parent.width - 32, 480)
        onUndoTapped: toast.show(qsTr("Undone"), false)
    }
    Loader { anchors.fill: parent; sourceComponent: shell.overlay }

    Component {
        id: menu
        ActionSheet {
            title: qsTr("Menu")
            actions: [{ key: "copy", label: qsTr("Copy"), glyph: "copy" }, { key: "delete", label: qsTr("Delete"), glyph: "trash", danger: true, line: true }]
            onChosen: key => { if (key === "delete") shell.overlay = sure; else { shell.closeOverlay(); toast.show(qsTr("Copied"), true) } }
        }
    }
    Component {
        id: sure
        ConfirmDialog {
            title: qsTr("Delete this?"); message: qsTr("This cannot be undone."); acceptText: qsTr("Delete")
            action: () => toast.show(qsTr("Deleted"), false)
        }
    }
}
