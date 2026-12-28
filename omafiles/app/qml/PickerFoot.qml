// SPDX-License-Identifier: MIT
// The dialog's bottom bar: the name to save as, what may be chosen, Cancel and the app's own word for yes.
// Beside each other where the window is wide, and only the name and the buttons where it is low.
import QtQuick
import Omakit

Rectangle {
    id: foot
    property bool low: false
    property bool closed: false
    property string note
    property string problem
    property string acceptText
    property bool acceptEnabled: false
    readonly property alias typed: field.text
    readonly property alias typing: field.activeFocus
    signal cancelled
    signal accepted
    readonly property bool wide: width >= 560
    readonly property bool switches: !low && (shell.filterNames.length > 1 || shell.choices.length > 0)

    function setName(name) { field.text = name }
    function focusName() { field.forceActiveFocus(); Qt.inputMethod.show() }

    color: theme.background
    visible: !closed
    height: closed ? 0 : (wide ? Math.max(words.implicitHeight, pair.implicitHeight) : (words.implicitHeight ? words.implicitHeight + 12 : 0) + pair.implicitHeight) + 28
    MouseArea { anchors.fill: parent }
    Rectangle { anchors.fill: parent; color: theme.raised }
    Line {}
    Column {
        id: words
        x: 16; y: foot.wide ? (foot.height - height) / 2 : 12
        width: foot.wide ? foot.width - 48 - pair.width : foot.width - 32
        spacing: 8
        Field {
            id: field
            objectName: "nameField"
            visible: shell.saving
            width: parent.width
            bad: foot.problem !== ""
            placeholderText: qsTr("Name")
            onAccepted: foot.accepted()
        }
        Txt { objectName: "nameProblem"; visible: text !== ""; width: parent.width; text: foot.problem; size: 13; color: theme.error; wrapMode: Text.Wrap; maximumLineCount: 2; elide: Text.ElideRight }
        Txt { objectName: "note"; visible: text !== "" && !foot.low; width: parent.width; text: foot.note; size: 13; color: ui.detail; elide: Text.ElideMiddle; maximumLineCount: 1 }
        Row {
            id: strip
            visible: foot.switches
            width: parent.width
            spacing: 12
            readonly property int each: filter.visible && options.visible ? (width - spacing) / 2 : width
            PushButton {
                id: filter
                objectName: "filterButton"
                visible: shell.filterNames.length > 1
                width: strip.each
                readonly property string name: shell.filterNames[picker.filter] || ""
                text: width < ui.px(160) ? name : qsTr("Show: %1").arg(name)
                onTapped: shell.show("filter")
            }
            PushButton {
                id: options
                objectName: "choicesButton"
                visible: shell.choices.length > 0
                width: strip.each
                text: shell.choices.length === 1 ? shell.choiceText(shell.choices[0]) : qsTr("Options")
                onTapped: shell.show("choices")
            }
        }
    }
    Pair {
        id: pair
        objectName: "answers"
        width: foot.wide ? Math.min(320, foot.width / 2 - 24) : foot.width - 32
        x: foot.width - width - 16
        y: foot.wide ? (foot.height - height) / 2 : foot.height - height - 16
        acceptText: foot.acceptText
        acceptEnabled: foot.acceptEnabled
        onCancelled: foot.cancelled()
        onAccepted: foot.accepted()
    }
}
