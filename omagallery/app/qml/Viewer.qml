// SPDX-License-Identifier: MIT
// One photo at a time on the whole screen. A swipe goes to the next, but never while the picture is
// enlarged: then it moves the picture, also at its edge.
import QtQuick
import Omakit

Rectangle {
    id: viewer
    required property var list
    required property string startId
    property bool bars: true
    property string currentId: startId
    property int lastIndex: 0
    readonly property var shot: list && list.revision >= 0 ? list.at(list.indexOf(currentId)) : ({})
    readonly property real footRoom: bars ? foot.height : 0
    readonly property Item current: pages.currentItem
    color: bars ? theme.background : "black"
    Behavior on color { ColorAnimation { duration: 120 } }

    function goTo(id) {
        const index = list.indexOf(id)
        if (index < 0) return false
        currentId = id
        lastIndex = index
        pages.place(index)
        return true
    }
    Component.onCompleted: goTo(startId)
    Connections {
        target: viewer.list
        function onChanged() {
            if (viewer.goTo(viewer.currentId)) return
            // This one is gone: on to the next, or the last there is.
            if (viewer.list.count === 0) shell.closeViewer()
            else viewer.goTo(viewer.list.idAt(Math.min(viewer.lastIndex, viewer.list.count - 1)))
        }
    }

    MouseArea { anchors.fill: parent }   // nothing falls through to what is below

    ListView {
        id: pages
        objectName: "pages"
        property bool placing: false
        anchors.fill: parent
        orientation: ListView.Horizontal
        model: viewer.list
        snapMode: ListView.SnapOneItem
        highlightRangeMode: ListView.StrictlyEnforceRange
        preferredHighlightBegin: 0; preferredHighlightEnd: 0
        highlightMoveDuration: 0
        boundsBehavior: Flickable.DragOverBounds
        keyNavigationEnabled: false
        cacheBuffer: Math.max(0, width)
        interactive: !viewer.current || (!viewer.current.enlarged && !viewer.current.pinching)
        function place(index) {
            placing = true
            currentIndex = index
            positionViewAtIndex(index, ListView.Beginning)
            placing = false
        }
        onCurrentIndexChanged: if (!placing && moving) {
            viewer.currentId = viewer.list.idAt(currentIndex)
            viewer.lastIndex = currentIndex
        }
        onWidthChanged: turned.restart()
        Timer { id: turned; interval: 0; onTriggered: viewer.goTo(viewer.currentId) }
        delegate: Photo {
            width: pages.width; height: pages.height
            current: ListView.isCurrentItem
            onTapped: viewer.bars = !viewer.bars
        }
    }

    Rectangle {
        id: head
        objectName: "viewerHead"
        width: parent.width; height: ui.barHeight
        visible: viewer.bars
        color: Qt.rgba(theme.background.r, theme.background.g, theme.background.b, .85)
        IconButton { id: end; objectName: "viewerBack"; x: 6; anchors.verticalCenter: parent.verticalCenter; glyph: "back"; text: qsTr("Back"); onTapped: shell.back() }
        Txt {
            objectName: "viewerName"
            anchors { left: end.right; leftMargin: 8; right: parent.right; rightMargin: 20; verticalCenter: parent.verticalCenter }
            text: viewer.shot.name || ""; size: 16; font.weight: Font.DemiBold; elide: Text.ElideMiddle
        }
    }
    Rectangle {
        id: foot
        objectName: "viewerFoot"
        anchors.bottom: parent.bottom
        width: parent.width
        height: shell.flat ? 56 : 24 + Math.ceil(ui.px(11.5) * 1.4) + 32
        visible: viewer.bars
        color: head.color
        Row {
            anchors { horizontalCenter: parent.horizontalCenter; top: parent.top; bottom: parent.bottom }
            Repeater {
                model: [
                    app.canShare ? { key: "share", label: qsTr("Share"), glyph: "share" } : null,
                    { key: "openWith", label: qsTr("Open with"), glyph: "open-with" },
                    { key: "details", label: qsTr("Details"), glyph: "info" },
                    { key: "trash", label: qsTr("Delete"), glyph: "trash" }
                ].filter(a => a)
                Press {
                    id: action
                    required property var modelData
                    objectName: "viewer-" + modelData.key
                    width: Math.min(120, (foot.width - 16) / (app.canShare ? 4 : 3)); height: foot.height
                    text: modelData.label
                    background: Rectangle { color: action.lit ? theme.pressed : "transparent" }
                    contentItem: Item {
                        Icon { id: icon; name: action.modelData.glyph; anchors.horizontalCenter: parent.horizontalCenter; y: label.visible ? 12 : (parent.height - height) / 2 }
                        Txt { id: label; visible: !shell.flat; anchors { horizontalCenter: parent.horizontalCenter; top: icon.bottom; topMargin: 4 } width: Math.min(implicitWidth, parent.width - 4); text: action.text; size: 11.5; fontSizeMode: Text.HorizontalFit; minimumPixelSize: 9; elide: Text.ElideRight }
                    }
                    onTapped: {
                        const id = viewer.currentId
                        if (modelData.key === "share") app.share([id])
                        else if (modelData.key === "trash") shell.trash([id])
                        else shell.show(modelData.key, { id: id })
                    }
                }
            }
        }
    }
}
