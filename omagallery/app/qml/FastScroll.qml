// SPDX-License-Identifier: MIT
// A handle at the side of a long grid. It comes with scrolling, and dragging it goes through the
// months. Everywhere else a touch goes to the grid.
import QtQuick
import Omakit

Item {
    id: scroll
    required property ListView view
    required property var rows
    property bool paused: false
    readonly property bool useful: view.contentHeight > view.height * 3 && height > 160
    readonly property bool awake: useful && !paused && (view.moving || grip.pressed || rest.running)
    readonly property real travel: height - grip.height - 16
    readonly property real place: {
        // Exact, unlike the view's own idea of its height.
        const top = view.itemAt(view.width / 2, view.contentY + 1)
        const index = top ? view.indexAt(view.width / 2, view.contentY + 1) : 0
        const all = rows.height() + view.bottomMargin - view.height
        return top && all > 0 ? Math.max(0, Math.min(1, (rows.yOf(index) + view.contentY - top.y) / all)) : 0
    }
    property real held: 0   // where the finger has it
    property string month

    function seek(part) {
        const y = part * Math.max(0, rows.height() + view.bottomMargin - view.height), row = rows.rowAt(y)
        if (row < 0) return
        view.positionViewAtIndex(row, ListView.Beginning)
        const item = view.itemAtIndex(row)
        if (item) view.contentY = item.y + y - rows.yOf(row)
        view.returnToBounds()
        month = rows.monthAt(row)
    }
    Timer { id: rest; interval: 1500 }
    Connections {
        target: scroll.view
        function onMovingChanged() { if (!scroll.view.moving) rest.restart() }
    }

    MouseArea {
        id: grip
        objectName: "grip"
        property real from
        width: 48; height: 56
        x: parent.width - width - 4
        y: 8 + scroll.travel * (pressed ? scroll.held : scroll.place)
        enabled: scroll.awake
        visible: opacity > 0
        opacity: scroll.awake ? 1 : 0
        Behavior on opacity { NumberAnimation { duration: 150 } }
        preventStealing: true
        onPressed: mouse => { from = mouse.y; scroll.view.cancelFlick(); scroll.held = scroll.place; scroll.month = scroll.rows.monthAt(scroll.view.indexAt(scroll.view.width / 2, scroll.view.contentY + 1)) }
        onPositionChanged: mouse => {
            const y = mapToItem(scroll, 0, mouse.y).y - from
            scroll.held = Math.max(0, Math.min(1, (y - 8) / Math.max(1, scroll.travel)))
            scroll.seek(scroll.held)
        }
        onReleased: rest.restart()
        onCanceled: rest.restart()
        Rectangle {
            anchors { right: parent.right; rightMargin: 6; verticalCenter: parent.verticalCenter }
            width: 32; height: 48
            radius: ui.radius(width, height)
            color: grip.pressed ? theme.accent : theme.raised
            border.width: grip.pressed ? 0 : 1; border.color: ui.detail
            Icon { anchors.centerIn: parent; name: "sort-handle"; size: 20; color: grip.pressed ? theme.onAccent : theme.foreground }
        }
    }
    Rectangle {
        objectName: "bubble"
        visible: grip.pressed && scroll.month !== ""
        anchors { right: grip.left; rightMargin: 12 }
        y: Math.max(8, Math.min(parent.height - height - 8, grip.y + (grip.height - height) / 2))
        width: words.implicitWidth + 32; height: words.implicitHeight + 24
        radius: ui.radius(width, height)
        color: theme.accent
        Txt { id: words; objectName: "bubbleText"; anchors.centerIn: parent; text: scroll.month; size: 16; font.weight: Font.DemiBold; color: theme.onAccent }
    }
}
