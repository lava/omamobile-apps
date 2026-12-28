// SPDX-License-Identifier: MIT
// Photos as a grid under headings, and all touch behaviour in it:
//   a swipe only scrolls;
//   a tap opens, or toggles while something is selected;
//   a long press selects, and the finger that stays down then selects all it passes.
import QtQuick
import Omakit

Item {
    id: grid
    required property var list
    readonly property var rows: list.rows
    readonly property int gap: 3
    readonly property int edge: 6
    readonly property int across: Math.max(app.months ? 4 : 3, Math.floor((width - 2 * edge) / (app.months ? 84 : 116)))
    readonly property int cell: Math.floor((width - 2 * edge + gap) / across)   // tile and gap
    readonly property int headHeight: Math.max(56, ui.px(15) * 2 + 24)
    readonly property alias view: view
    property int litIndex: -1

    function shape() { if (width > 0) rows.setShape(across, cell, headHeight) }
    onAcrossChanged: shape()
    onCellChanged: shape()
    onHeadHeightChanged: shape()
    onListChanged: shape()
    Component.onCompleted: shape()

    function toTop() { view.cancelFlick(); view.positionViewAtBeginning() }
    // Brings a photo onto the screen if it is not there.
    function reveal(id) {
        const row = rows.rowOf(list.indexOf(id))
        if (row >= 0) view.positionViewAtIndex(row, ListView.Contain)
    }
    // The photo at a place of the view, or -1.
    function photoAt(x, y) {
        const row = view.itemAt(view.width / 2, y + view.contentY)
        const column = Math.floor((x - edge) / cell)
        return row && row.size > 0 && column >= 0 && column < row.size ? row.first + column : -1
    }
    // For a finger that selects: between two photos, or on a heading, the nearest before.
    function nearest(x, y) {
        const row = view.itemAt(view.width / 2, Math.max(0, Math.min(view.height - 1, y)) + view.contentY)
        if (!row) return y > 0 ? list.count - 1 : 0
        return row.size === 0 ? row.first : row.first + Math.max(0, Math.min(row.size - 1, Math.floor((x - edge) / cell)))
    }

    // When photos come or go, what is being looked at stays where it is.
    property var mark: null
    Connections {
        target: grid.rows
        function onAboutToChange() {
            const row = view.itemAt(view.width / 2, view.contentY + 1)
            const top = view.contentY - view.originY < 2
            grid.mark = row && !top ? { id: grid.rows.idOf(view.indexAt(view.width / 2, view.contentY + 1)), heading: row.size === 0, off: view.contentY - row.y } : null
        }
        function onChanged() {
            if (!grid.mark) { if (!touch.pressed) view.positionViewAtBeginning(); return }
            const photo = grid.list.indexOf(grid.mark.id)
            if (photo < 0) { view.returnToBounds(); return }
            const row = grid.rows.rowOf(photo) - (grid.mark.heading ? 1 : 0)
            view.forceLayout()
            const now = view.itemAtIndex(row)
            if (now && Math.abs(view.contentY - now.y - grid.mark.off) < 2) return
            view.positionViewAtIndex(row, ListView.Beginning)
            const there = view.itemAtIndex(row)
            if (there) view.contentY = there.y + grid.mark.off
            view.returnToBounds()
        }
    }

    ListView {
        id: view
        objectName: "rows"
        anchors.fill: parent
        model: grid.rows
        reuseItems: true
        cacheBuffer: Math.max(200, height / 2)
        clip: true
        currentIndex: -1
        keyNavigationEnabled: false
        bottomMargin: 24
        boundsBehavior: Flickable.StopAtBounds
        maximumFlickVelocity: 9000
        delegate: Item {
            id: row
            required property string heading
            required property int first
            required property int size
            objectName: "row"
            width: ListView.view ? ListView.view.width : 0
            height: size > 0 ? grid.cell : grid.headHeight
            Txt {
                objectName: "heading"
                visible: row.size === 0
                x: 16; width: parent.width - 32
                anchors { bottom: parent.bottom; bottomMargin: 10 }
                text: row.heading; size: 15; font.weight: Font.DemiBold; elide: Text.ElideRight
                Accessible.role: Accessible.Heading
            }
            Repeater {
                model: row.size > 0 ? grid.across : 0
                Tile {
                    id: tile
                    required property int index
                    readonly property int photo: index < row.size ? row.first + index : -1
                    readonly property var shot: grid.list.revision >= 0 ? grid.list.at(photo) : ({})
                    objectName: "tile"
                    x: grid.edge + index * grid.cell
                    width: grid.cell - grid.gap; height: width
                    visible: photo >= 0
                    fileId: shot.id || ""; version: shot.version || ""; name: shot.name || ""; video: !!shot.video
                    selecting: selection.active
                    selected: selection.revision >= 0 && selection.has(fileId)
                    lit: grid.litIndex === photo && photo >= 0
                    Accessible.onPressAction: grid.tapped(photo)
                }
            }
        }

        // One area for all tiles, always over the visible part. A tile's own would go away with it
        // when a selecting finger scrolls the grid.
        MouseArea {
            id: touch
            property point start
            property point at
            property bool wandered: false
            property bool held: false
            parent: view.contentItem
            y: view.contentY
            width: view.width; height: view.height
            pressAndHoldInterval: 450
            preventStealing: held
            onPressed: mouse => { start = Qt.point(mouse.x, mouse.y); at = start; wandered = false; held = false; delay.restart() }
            onPositionChanged: mouse => {
                at = Qt.point(mouse.x, mouse.y)
                if (held) selection.dragTo(grid.nearest(at.x, at.y))
                else if (!wandered && Math.hypot(mouse.x - start.x, mouse.y - start.y) > 10) { wandered = true; unlight() }
            }
            onPressAndHold: {
                const photo = grid.photoAt(start.x, start.y)
                if (wandered || photo < 0) return
                unlight()
                held = true
                selection.beginDrag(photo)
            }
            onReleased: { unlight(); done.restart() }
            onCanceled: { unlight(); held = false; wandered = true }
            onClicked: if (!wandered && !held) grid.tapped(grid.photoAt(start.x, start.y))
            function unlight() { delay.stop(); grid.litIndex = -1 }
            Timer { id: delay; interval: 90; onTriggered: if (touch.pressed && !touch.wandered) grid.litIndex = grid.photoAt(touch.start.x, touch.start.y) }
            Timer { id: done; interval: 0; onTriggered: touch.held = false } // after `clicked`
            // Near an edge a selecting finger scrolls, faster the closer it is.
            Timer {
                readonly property real pull: !touch.held || !touch.pressed ? 0
                    : touch.at.y < 64 ? touch.at.y - 64 : touch.at.y > view.height - 64 ? touch.at.y - view.height + 64 : 0
                interval: 16; repeat: true
                running: pull !== 0
                onTriggered: {
                    const least = view.originY, most = Math.max(least, view.originY + view.contentHeight + view.bottomMargin - view.height)
                    view.contentY = Math.max(least, Math.min(most, view.contentY + Math.max(-16, Math.min(16, pull / 4))))
                    selection.dragTo(grid.nearest(touch.at.x, touch.at.y))
                }
            }
        }
    }
    function tapped(photo) {
        if (photo < 0) return
        if (selection.active) selection.toggle(list.idAt(photo))
        else shell.look(list, photo)
    }

    FastScroll { objectName: "fastScroll"; anchors.fill: parent; view: view; rows: grid.rows; paused: touch.held }

    Message {
        objectName: "message"
        anchors.fill: parent
        visible: app.complete && grid.list.count === 0
        glyph: "pictures"
        text: shell.inAlbum ? qsTr("Nothing here any more") : app.hasPlaces ? qsTr("No photos yet") : qsTr("There is no Pictures folder yet")
        more: shell.inAlbum ? "" : qsTr("Photos and videos in the Pictures and Videos folders appear here by themselves.")
    }
}
