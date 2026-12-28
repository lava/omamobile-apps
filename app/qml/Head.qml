// SPDX-License-Identifier: MIT
// The bar at the top: an optional way back, the title with a line below it, and one button.
import QtQuick
import Omakit

Item {
    id: head
    property string title
    property string detail
    property bool goesBack: false
    property string glyph
    property string glyphText
    signal tapped
    // A second button, where one floating at the bottom would cover too much.
    property string glyph2
    property string glyph2Text
    signal tapped2
    height: Math.max(ui.barHeight, words.implicitHeight + 16)
    IconButton {
        id: away
        objectName: "backButton"
        visible: head.goesBack
        x: 6; anchors.verticalCenter: parent.verticalCenter
        glyph: "back"; text: qsTr("Back")
        onTapped: shell.back()
    }
    Column {
        id: words
        anchors { left: parent.left; leftMargin: head.goesBack ? 62 : 20; right: parent.right; rightMargin: head.glyph2 ? 118 : head.glyph ? 62 : 20; verticalCenter: parent.verticalCenter }
        spacing: 2
        Txt { objectName: "title"; width: parent.width; text: head.title; size: 18; font.weight: Font.DemiBold; elide: Text.ElideRight }
        Txt { objectName: "titleDetail"; width: parent.width; visible: text !== ""; text: head.detail; size: 12.5; color: ui.detail; elide: Text.ElideRight }
    }
    IconButton {
        objectName: "headButton"
        visible: head.glyph !== ""
        anchors { right: parent.right; rightMargin: 6; verticalCenter: parent.verticalCenter }
        glyph: head.glyph; text: head.glyphText
        onTapped: head.tapped()
    }
    IconButton {
        objectName: "headButton2"
        visible: head.glyph2 !== ""
        anchors { right: parent.right; rightMargin: 62; verticalCenter: parent.verticalCenter }
        glyph: head.glyph2; text: head.glyph2Text
        onTapped: head.tapped2()
    }
}
