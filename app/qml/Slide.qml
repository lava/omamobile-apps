// SPDX-License-Identifier: MIT
// A handle that has to be pulled across: a pocket or a cheek does not do that. It needs nothing of
// the app around it, as the shell's card over the lock screen uses the same file (docs/shell/).
import QtQuick

Item {
    id: slide
    property string text
    property color ink: "white"
    property color fill: "gray"
    property color handleColor: "white"
    property color handleInk: "black"
    property string fontFamily: "monospace"
    property int fontSize: 18
    property real radius: 0
    /// How far the handle must get, from 0 to 1.
    property real enough: .7
    readonly property real room: width - handle.width - 12
    readonly property real fraction: room > 0 ? (handle.x - 6) / room : 0
    signal done
    implicitHeight: 76

    Rectangle { anchors.fill: parent; color: slide.fill; radius: Math.min(slide.radius, height / 2) }
    Text {
        anchors { left: parent.left; leftMargin: handle.width + 20; right: parent.right; rightMargin: 16; verticalCenter: parent.verticalCenter }
        horizontalAlignment: Text.AlignHCenter
        text: slide.text; textFormat: Text.PlainText
        color: slide.ink; opacity: Math.max(0, 1 - slide.fraction * 1.6)
        font.family: slide.fontFamily; font.pixelSize: slide.fontSize; font.weight: Font.DemiBold
        elide: Text.ElideRight; fontSizeMode: Text.HorizontalFit; minimumPixelSize: 13
    }
    Rectangle {
        id: handle
        objectName: "handle"
        x: 6; y: 6
        width: height; height: parent.height - 12
        radius: Math.min(slide.radius, height / 2)
        color: slide.handleColor
        Text { anchors.centerIn: parent; text: "»"; textFormat: Text.PlainText; color: slide.handleInk; font.family: slide.fontFamily; font.pixelSize: 30 }
        NumberAnimation on x { id: back; running: false; to: 6; duration: 180; easing.type: Easing.OutCubic }
    }
    MouseArea {
        id: touch
        objectName: "slideTouch"
        property real grabbed: -1
        anchors.fill: parent
        preventStealing: true
        onPressed: mouse => { if (mouse.x <= handle.width + 24) { back.stop(); grabbed = mouse.x - handle.x } }
        onPositionChanged: mouse => { if (grabbed >= 0) handle.x = Math.max(6, Math.min(6 + slide.room, mouse.x - grabbed)) }
        onReleased: finish(slide.fraction >= slide.enough)
        onCanceled: finish(false)
        function finish(far) {
            const was = grabbed >= 0
            grabbed = -1
            back.restart()
            if (was && far) slide.done()
        }
    }
    Accessible.role: Accessible.Button
    Accessible.name: text
    Accessible.onPressAction: slide.done()
}
