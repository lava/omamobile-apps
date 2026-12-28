// SPDX-License-Identifier: MIT
// The files, as a list or a grid, and what stands in for them: loading, empty, error.
import QtQuick
import Omakit

Item {
    id: view
    readonly property bool grid: (app.prefs && app.prefs.view) === "grid"
    readonly property Flickable flick: grid ? tiles : rows
    readonly property bool failed: app.error !== ""
    readonly property bool empty: !failed && !app.loading && files.count === 0
    property int bottomRoom: 24
    // Where each folder was left, so that going up lands where one was.
    property var places: ({})
    property real wanted: -1

    function leaveMark() { if (!app.searching) places[app.dir] = flick.contentY - flick.originY }
    // The list may fill in several steps, so the place is sought again until loading ends or a finger scrolls.
    function arrive() { wanted = places[app.dir] || 0; settle() }
    function settle() {
        if (wanted < 0) return
        flick.contentY = flick.originY + Math.min(wanted, Math.max(0, flick.contentHeight - flick.height + bottomRoom))
    }
    // The last rows may have come in just now and not be laid out yet.
    function arrived() { if (wanted > 0) flick.forceLayout(); settle(); wanted = -1 }
    function reveal(id) {
        const all = []
        for (let i = 0; i < files.count; i++) all.push(i)
        const row = files.ids(all).indexOf(id)
        if (row < 0) return false
        wanted = -1
        if (grid) tiles.positionViewAtIndex(row, GridView.Contain)
        else rows.positionViewAtIndex(row, ListView.Contain)
        return true
    }
    onGridChanged: Qt.callLater(() => { wanted = 0; settle(); wanted = -1 })

    Connections {
        target: app
        // Matches start at the top; ending the search goes back to the old place.
        function onSearchingChanged() { if (app.searching) { view.wanted = 0; view.settle(); view.wanted = -1 } else view.arrive() }
        function onLoadingChanged() { if (!app.loading) Qt.callLater(view.arrived) }
    }
    ListView {
        id: rows
        objectName: "rows"
        anchors.fill: parent
        visible: !view.grid && !view.failed
        model: view.grid ? null : files
        delegate: FileRow {}
        reuseItems: true
        cacheBuffer: 240
        clip: true
        currentIndex: -1
        keyNavigationEnabled: false
        bottomMargin: view.bottomRoom
        boundsBehavior: Flickable.StopAtBounds
        maximumFlickVelocity: 7000
        onContentHeightChanged: if (view.wanted > 0) Qt.callLater(view.settle)
        onMovementStarted: { view.wanted = -1; shell.dropKeyboard() }
        onMovementEnded: view.leaveMark()
    }
    GridView {
        id: tiles
        objectName: "tiles"
        readonly property int across: Math.max(2, Math.floor((width - 20) / Math.max(156, 140 * theme.fontScale)))
        x: 10; width: parent.width - 20; height: parent.height
        visible: view.grid && !view.failed
        model: view.grid ? files : null
        delegate: FileTile {}
        reuseItems: true
        cacheBuffer: 240
        clip: true
        currentIndex: -1
        keyNavigationEnabled: false
        cellWidth: Math.floor(width / across)
        cellHeight: Math.floor(cellWidth * .72) + Math.max(52, ui.px(13) * 3) + 12
        bottomMargin: view.bottomRoom
        boundsBehavior: Flickable.StopAtBounds
        maximumFlickVelocity: 7000
        onContentHeightChanged: if (view.wanted > 0) Qt.callLater(view.settle)
        onMovementStarted: { view.wanted = -1; shell.dropKeyboard() }
        onMovementEnded: view.leaveMark()
    }
    Rectangle {
        anchors { right: parent.right; rightMargin: 2 }
        visible: view.flick.moving && view.flick.visibleArea.heightRatio < 1
        width: 3
        height: Math.max(32, view.height * view.flick.visibleArea.heightRatio)
        y: Math.max(0, Math.min(1, view.flick.visibleArea.yPosition / Math.max(.0001, 1 - view.flick.visibleArea.heightRatio))) * (view.height - height)
        color: ui.detail
    }

    // Quick folders never show it.
    Timer { id: patience; interval: 250; running: app.loading }
    Busy {
        objectName: "busy"
        width: parent.width
        visible: app.loading && !patience.running && !view.failed
    }

    Flickable {
        objectName: "message"
        anchors.fill: parent
        visible: view.failed || view.empty
        clip: true
        contentHeight: Math.max(height, message.implicitHeight + 32)
        boundsBehavior: Flickable.StopAtBounds
        Column {
            id: message
            anchors.centerIn: parent
            width: Math.min(parent.width - 64, 360)
            spacing: 16
            Icon {
                anchors.horizontalCenter: parent.horizontalCenter
                size: 48
                name: view.failed ? "alert" : app.searching ? "search" : app.inTrash ? "trash" : "folder"
                color: view.failed ? theme.error : ui.detail
            }
            Txt {
                objectName: "messageText"
                width: parent.width
                horizontalAlignment: Text.AlignHCenter; wrapMode: Text.Wrap
                color: view.failed ? theme.foreground : ui.detail
                text: view.failed ? app.error : app.searching ? qsTr("Nothing found") : app.inTrash ? qsTr("The trash is empty") : qsTr("This folder is empty")
            }
            PushButton { visible: view.failed; anchors.horizontalCenter: parent.horizontalCenter; width: Math.min(parent.width, 200); text: qsTr("Try again"); onTapped: app.reload() }
            PushButton { visible: view.failed && app.canGoUp; anchors.horizontalCenter: parent.horizontalCenter; width: Math.min(parent.width, 200); text: qsTr("Go up"); onTapped: app.goUp() }
        }
    }
}
