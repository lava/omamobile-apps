// SPDX-License-Identifier: MIT
// What the dialog is for and who asks, with the places, search and more. As TopBar while searching.
import QtQuick
import Omakit

Item {
    id: bar
    property string title
    property string subtitle
    property bool searching: false
    height: Math.max(ui.barHeight, words.implicitHeight + 16)
    function begin() { field.text = ""; field.forceActiveFocus(); Qt.inputMethod.show() }
    function halt() { typing.stop(); field.text = "" }

    IconButton {
        id: menu
        objectName: "menuButton"
        x: 6; anchors.verticalCenter: parent.verticalCenter
        glyph: bar.searching ? "close" : "menu"
        text: bar.searching ? qsTr("End search") : qsTr("Places")
        onTapped: bar.searching ? shell.endSearch() : shell.show("drawer")
    }
    Column {
        id: words
        anchors { left: menu.right; leftMargin: 8; right: find.left; rightMargin: 4; verticalCenter: parent.verticalCenter }
        visible: !bar.searching
        spacing: 2
        Txt { objectName: "title"; width: parent.width; text: bar.title; size: 18; font.weight: Font.DemiBold; elide: Text.ElideRight; maximumLineCount: 1 }
        Txt { objectName: "asker"; width: parent.width; visible: text !== ""; text: bar.subtitle; size: 12.5; color: ui.detail; elide: Text.ElideRight; maximumLineCount: 1 }
    }
    Field {
        id: field
        objectName: "searchField"
        bare: true
        anchors { left: menu.right; leftMargin: 4; right: more.left; verticalCenter: parent.verticalCenter }
        visible: bar.searching
        placeholderText: qsTr("Search in %1").arg(app.title)
        onTextChanged: if (bar.searching) typing.restart()
        onAccepted: { typing.stop(); app.search(text); shell.dropKeyboard() }
        Timer { id: typing; interval: 250; onTriggered: if (bar.searching) app.search(field.text) }
    }
    IconButton {
        id: find
        objectName: "searchButton"
        anchors { right: more.left; verticalCenter: parent.verticalCenter }
        visible: !bar.searching
        glyph: "search"; text: qsTr("Search")
        onTapped: shell.beginSearch()
    }
    IconButton {
        id: more
        objectName: "overflowButton"
        anchors { right: parent.right; rightMargin: 6; verticalCenter: parent.verticalCenter }
        glyph: "more"; text: qsTr("More")
        onTapped: shell.show("menu")
    }
}
