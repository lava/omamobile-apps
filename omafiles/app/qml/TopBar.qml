// SPDX-License-Identifier: MIT
// Menu, title, search, overflow. While searching, the text field takes the title's place.
import QtQuick
import Omakit

Item {
    id: bar
    property bool searching: false
    height: ui.barHeight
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
    Txt {
        objectName: "title"
        anchors { left: menu.right; leftMargin: 8; right: find.left; rightMargin: 4; verticalCenter: parent.verticalCenter }
        visible: !bar.searching
        text: app.title; size: 18; font.weight: Font.DemiBold; elide: Text.ElideMiddle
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
