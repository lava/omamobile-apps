// SPDX-License-Identifier: MIT
// What fills the screen while something rings. Like Slide it takes all it needs as properties, so
// that the shell can show it over the lock screen. It snoozes and dismisses, and nothing else.
import QtQuick

Item {
    id: card
    property var ringing: []         // [{id, kind, label, due: {text}, snooze_minutes}]
    property real now: Date.now()
    property color background: "black"
    property color foreground: "white"
    property color accent: "white"
    property color inkOnAccent: "black"
    property string fontFamily: "monospace"
    property real fontScale: 1
    property real radius: 0
    signal snooze(var ids)
    signal dismiss(var ids)
    readonly property bool wide: width > height
    readonly property var first: ringing.length ? ringing[0] : ({ id: "", kind: "alarm", label: "", snooze_minutes: 9 })
    function ids() { return ringing.map(r => r.id) }
    function px(size) { return Math.round(size * fontScale) }
    function name(r) { return r.label || (r.kind === "timer" ? qsTr("Time is up") : qsTr("Alarm")) }

    Rectangle { anchors.fill: parent; color: card.background }
    Rectangle {
        anchors.fill: parent
        gradient: Gradient {
            GradientStop { position: 0; color: Qt.rgba(card.accent.r, card.accent.g, card.accent.b, .30) }
            GradientStop { position: .6; color: Qt.rgba(card.accent.r, card.accent.g, card.accent.b, .04) }
        }
    }
    MouseArea { anchors.fill: parent }

    Item {
        id: above
        width: card.wide ? card.width / 2 : card.width
        height: card.wide ? card.height : slides.y
        Column {
            anchors.centerIn: parent
            width: parent.width - 48
            spacing: 14
            Text {
                objectName: "ringTime"
                width: parent.width; horizontalAlignment: Text.AlignHCenter
                text: new Date(card.now).toLocaleTimeString(Qt.locale("en_GB"), "HH:mm"); textFormat: Text.PlainText
                color: card.foreground
                font.family: card.fontFamily; font.pixelSize: card.px(84); minimumPixelSize: 30; fontSizeMode: Text.HorizontalFit
            }
            Repeater {
                model: card.ringing.slice(0, card.height < 400 ? 2 : 3)
                Text {
                    required property var modelData
                    objectName: "ringLabel"
                    width: above.width - 48; horizontalAlignment: Text.AlignHCenter
                    text: card.name(modelData); textFormat: Text.PlainText
                    color: card.foreground
                    font.family: card.fontFamily; font.pixelSize: card.px(card.ringing.length > 1 ? 20 : 26); font.weight: Font.DemiBold
                    wrapMode: Text.WrapAtWordBoundaryOrAnywhere; maximumLineCount: 2; elide: Text.ElideRight
                }
            }
            Text {
                visible: card.ringing.length > 3
                width: parent.width; horizontalAlignment: Text.AlignHCenter
                text: qsTr("and %1 more").arg(card.ringing.length - 3); textFormat: Text.PlainText
                color: card.foreground; opacity: .75
                font.family: card.fontFamily; font.pixelSize: card.px(15)
            }
        }
    }
    Column {
        id: slides
        // Away from the sides, where the system's Back swipe begins.
        x: card.wide ? card.width / 2 + 16 : 32
        width: (card.wide ? card.width / 2 : card.width) - (card.wide ? 48 : 64)
        y: card.wide ? (card.height - height) / 2 : card.height - height - Math.max(40, card.height * .09)
        spacing: 28
        Slide {
            objectName: "snoozeSlide"
            width: parent.width
            text: qsTr("Snooze %1 min").arg(card.first.snooze_minutes)
            fill: Qt.rgba(card.foreground.r, card.foreground.g, card.foreground.b, .14); ink: card.foreground
            handleColor: card.foreground; handleInk: card.background
            fontFamily: card.fontFamily; fontSize: card.px(17); radius: card.radius
            onDone: card.snooze(card.ids())
        }
        Slide {
            objectName: "dismissSlide"
            width: parent.width
            text: qsTr("Dismiss")
            fill: card.accent; ink: card.inkOnAccent
            handleColor: card.inkOnAccent; handleInk: card.accent
            fontFamily: card.fontFamily; fontSize: card.px(17); radius: card.radius
            onDone: card.dismiss(card.ids())
        }
    }
}
